# Rust

Les règles marquées **`lint`** sont vérifiées par `cargo clippy` ou `cargo fmt`. Les règles communes (nommage, langue, commentaires) sont dans [`AGENTS.md`](../../AGENTS.md).

## Les crates

| Crate | Dossier | Contenu | Dépend de |
|---|---|---|---|
| `miroar-protocol` | `protocol/` | Format vidéo et négociation, en-tête des paquets, découpage et FEC, chiffrement, messages de contrôle, appairage | Aucun système, aucune interface |
| `miroar-logging` | `logging/` | Journaux de l'hôte et du client : format des lignes, fichiers par jour et par taille, effacement des plus anciens, relecture de l'historique par pages | `miroar-protocol` |
| `miroar-update` | `update/` | Mises à jour du serveur et du client : dernière Release GitHub, téléchargement par `curl`, empreinte SHA-256, remplacement de l'exécutable (Windows) ou de l'app (macOS), relance | Aucune autre crate de Miroar, ni Tauri |
| `miroar-server` | `server/` | Serveur Windows : capture (DXGI), encodage (NVENC), audio (WASAPI), envoi UDP, canal de contrôle. Le code Windows est dans `server/src/windows/` | `miroar-protocol`, `miroar-logging`, `miroar-update` |
| `miroar-client-core` | `client-core/` | Cœur du client : connexion, réception, réassemblage, décodage (VideoToolbox), rendu (Metal), fenêtre du flux, audio, statistiques. Le code macOS est dans `client-core/src/macos/` | `miroar-protocol` |
| `miroar` | `app/src-tauri/` | L'exécutable Tauri : relaie le cœur du client vers la fenêtre Vue | `miroar-client-core`, `miroar-logging`, `miroar-update`, Tauri |

- **Le protocole ne dépend de rien d'autre** : ni d'un système, ni de Tauri. Le serveur et le client appliquent les mêmes règles (négociation, découpage, FEC, chiffrement) parce qu'elles sont écrites une seule fois.
- **Le cœur du client ne connaît pas Tauri.** Une interface native (SwiftUI) doit pouvoir le reprendre tel quel. Il signale ce qui change par des fonctions de rappel, et l'app les relaie en événements Tauri.
- **La vidéo ne passe jamais par la WebView** : du socket UDP à l'écran, tout reste en Rust natif, sans copie vers la mémoire centrale quand le système le permet.
- **L'app reste mince** : elle relaie, elle ne décide pas.
- **Le code propre à un système** est dans `server/src/windows/` ou `client-core/src/macos/`, et nulle part ailleurs, sauf l'installation des mises à jour (`update/src/install.rs`), qui ne fait qu'appeler les outils du système (`tar`, `ditto`). Ailleurs, une implémentation de repli (mire de test, faux décodeur) permet de compiler et de tester sous Linux. `./scripts/xcheck.sh` vérifie le code Windows et macOS depuis Linux.

## Code

- `cargo fmt` décide de la mise en forme. **`lint`**
- `cargo clippy -- -D warnings` sans avertissement ; un `#[allow(…)]` dit pourquoi en une ligne. **`lint`**
- **Fonctions courtes et unitaires** : une fonction fait une seule chose, et son nom dit laquelle. Un bloc qu'on voudrait précéder d'un commentaire pour dire ce qu'il fait devient une fonction, et le commentaire son nom.
- **Imbrication** : au-delà de trois niveaux de blocs, on extrait une fonction. `let … else`, `?` et le retour anticipé restent idiomatiques en Rust, contrairement au front.
- **Erreurs** : `Result` et `?` ; `unwrap()` et `expect()` seulement quand l'échec est impossible, avec la raison dans `expect`. Un verrou empoisonné se récupère (`unwrap_or_else(|e| e.into_inner())`).
- **`unsafe`** : le bloc le plus petit possible, précédé de `// SAFETY:` qui dit pourquoi l'appel est sûr. **`lint`**
- **Chemin critique** (capture, encodage, envoi, réception, décodage, rendu) : pas d'allocation par paquet ni de verrou partagé avec l'interface ; les tampons se réutilisent.
- **Tests** : la logique (protocole, réassemblage, FEC, chiffrement, gigue audio) est testée sans système ni matériel. Le test de bout en bout fait passer un flux de mire par de vrais sockets en boucle locale.

## Textes et journaux

- **Textes affichés** : le Rust n'en affiche pas ; il rend des codes d'erreur (`kind`) que le front traduit.
- **Journaux** : `log::error!`, `warn!`, `info!`, `debug!`, **en anglais**, une phrase qui commence par une majuscule, sans point final : `log::info!("Connecting to {name:?}")`. Une valeur citée l'est avec `{:?}`, qui l'écrit entre guillemets droits. On dit `host` et `client`, jamais `PC`, `Mac` ni `server` dans un message.
- **Niveaux** : `error` quand une fonction attendue échoue (flux interrompu, fichier non enregistré), `warn` pour un repli ou une dégradation (son coupé, réglage refusé), `info` pour les étapes d'une session (connexion, format négocié, fin), `debug` pour le détail utile au diagnostic. Rien par image ni par paquet au-dessus de `debug`.
- **Format** : `miroar-logging` écrit `2026-12-17 10:45:47.123 INFO  capture    Capturing display 0` (heure locale, niveau et module alignés) dans `host-AAAA-MM-JJ.log` ou `client-AAAA-MM-JJ.log` : `%LOCALAPPDATA%\Miroar\logs` sous Windows, `~/Library/Logs/Miroar` sous macOS. `MIROAR_LOG=debug` montre le détail.

## Commentaires

Les règles d'[`AGENTS.md`](../../AGENTS.md) s'appliquent : par défaut, pas de commentaire. En Rust en particulier :

- `//!` en tête d'un module : son rôle et ce qui ne se voit pas dans le code (contrainte d'un système, choix d'architecture), en quelques lignes.
- `///` sur un élément public seulement quand son nom ne suffit pas : unité, cas limite, contrainte d'appel.
- `// SAFETY:` devant chaque `unsafe`, toujours.
- Pas de commentaire qui paraphrase le code, nomme un champ déjà clair ou raconte l'historique.
