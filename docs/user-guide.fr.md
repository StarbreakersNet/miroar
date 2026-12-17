# Guide utilisateur de Miroar

*[English version](user-guide.md)*

Miroar affiche l'écran d'un **hôte** (un ordinateur sous Windows) sur un **client** (un Mac), sur votre réseau local, avec une faible latence et un texte net. Ce guide explique comment installer les deux côtés, les appairer, les réglages, les mises à jour et que faire quand quelque chose ne va pas.

## Sommaire

- [Ce que fait Miroar, et ce qu'il ne fait pas](#ce-que-fait-miroar-et-ce-quil-ne-fait-pas)
- [Prérequis](#prérequis)
- [Installer l'hôte](#installer-lhôte)
- [Installer le client](#installer-le-client)
- [Appairer le client avec l'hôte](#appairer-le-client-avec-lhôte)
- [Regarder l'hôte](#regarder-lhôte)
- [Réglages du client](#réglages-du-client)
- [Réglages de l'hôte](#réglages-de-lhôte)
- [Mises à jour](#mises-à-jour)
- [Journaux](#journaux)
- [Dépannage](#dépannage)
- [Désinstaller Miroar](#désinstaller-miroar)

## Ce que fait Miroar, et ce qu'il ne fait pas

Miroar sert à **regarder** un écran, pas à piloter un ordinateur :

- **Visionnage seul.** Aucune entrée clavier, souris ou manette ne part du client vers l'hôte. Utilisez le clavier, la souris et les manettes de l'hôte ; le client ne fait qu'afficher l'image et jouer le son.
- **Le contenu protégé est noir.** Les vidéos protégées par DRM (services de streaming, certains lecteurs et jeux) sont masquées en noir par Windows dès que l'écran est capturé, comme dans tout outil de capture. Miroar ne contourne pas cette protection : regardez ces contenus directement sur le client.
- **Un client à la fois.** Pendant qu'un client regarde l'hôte, un autre client qui tente de se connecter apprend que l'hôte est occupé.
- **Réseau local d'abord.** L'hôte et le client doivent se joindre directement, sur le même réseau. Pour regarder depuis l'extérieur, reliez le client à votre réseau domestique par un VPN (WireGuard, Tailscale…) ; Miroar ne traverse pas les box et routeurs tout seul.

## Prérequis

### Hôte

- Windows 11 (64 bits).
- Une carte graphique NVIDIA avec un pilote récent. Une GeForce GTX série 16, RTX série 20 ou plus récente encode le meilleur format (HEVC 4:4:4, 10 bits) ; une carte plus ancienne se replie sur ce qu'elle sait encoder.
- L'écran à montrer branché et allumé : Miroar capture un vrai écran, à sa définition et à sa fréquence.
- Pour le HDR : un écran HDR, avec **Utiliser le HDR** activé dans Windows (Paramètres > Système > Affichage).

### Client

- Un Mac à puce Apple (M1 ou plus récent), sous macOS 13 Ventura ou plus récent.
- Pour 165 i/s : un écran qui tourne à 165 Hz. L'écran intégré d'un MacBook monte à 120 Hz.

### Réseau

- Une connexion **filaire** (Ethernet) des deux côtés est fortement conseillée : le flux utilise de 300 à 800 Mbit/s par défaut. En Wi-Fi, baissez le débit (voir [Réglages du client](#réglages-du-client)).
- L'adresse IP de l'hôte sur votre réseau (par exemple `192.168.1.20`). Sur l'hôte : Paramètres > Réseau et Internet > Ethernet (ou Wi-Fi) > **Adresse IPv4**. Donner à l'hôte une adresse fixe dans votre box évite d'en retaper une nouvelle plus tard.

## Installer l'hôte

1. Téléchargez `Miroar-Server-Windows.zip` depuis la dernière [version publiée](https://github.com/StarbreakersNet/miroar/releases/latest).
2. Extrayez-le dans un dossier à vous, que vous gardez, par exemple `C:\Users\<vous>\Miroar`. Évitez `C:\Program Files` : Miroar se met à jour tout seul et doit pouvoir écrire dans son dossier.
3. Lancez `miroar-server.exe`. Une fenêtre de console s'ouvre et montre ce que fait le serveur ; laissez-la ouverte tant que vous voulez être regardé.

### Premier lancement sous Windows

- **"Windows a protégé votre ordinateur"** (SmartScreen) : Miroar n'est pas connu de SmartScreen. Cliquez sur **Informations complémentaires**, puis **Exécuter quand même**. Windows ne pose la question que pour le fichier téléchargé : les mises à jour automatiques démarrent sans cette étape.
- **Le pare-feu Windows** demande si `miroar-server` peut communiquer sur les réseaux : autorisez-le sur les **réseaux privés**. Le client se connecte à l'hôte sur le port TCP **47300**.
- Votre réseau doit être **privé** dans Windows (Paramètres > Réseau et Internet > Ethernet ou Wi-Fi > **Type de profil réseau** > Privé). Sur un réseau public, le pare-feu bloque le client.

Si vous avez fermé la demande du pare-feu, autorisez l'application après coup : Sécurité Windows > Pare-feu et protection du réseau > **Autoriser une application via le pare-feu** > Modifier les paramètres > cochez `miroar-server` pour **Privé**.

### Vérifier l'hôte

Avant la première connexion, vous pouvez vérifier que l'hôte sait capturer et encoder, sans client. Ouvrez un terminal dans le dossier de Miroar (dans l'Explorateur de fichiers, clic droit sur le fond du dossier > **Ouvrir dans le Terminal**) et lancez :

```
.\miroar-server.exe --check
```

Pendant quelques secondes, il capture l'écran, l'encode avec NVENC et enregistre le son, puis indique ce qui marche : capture, format d'encodage (4:4:4 ou 4:2:0, 8 ou 10 bits), HDR et son. Une ligne en rouge dit ce qui a échoué ; voir [Dépannage](#dépannage).

## Installer le client

1. Téléchargez `Miroar-macOS.zip` depuis la dernière [version publiée](https://github.com/StarbreakersNet/miroar/releases/latest). Safari le décompresse tout seul ; sinon, double-cliquez sur le zip.
2. Déplacez `Miroar.app` dans le dossier **Applications**. Laissez-la là : macOS donne l'accès au réseau plus sûrement aux apps rangées dans Applications, et les mises à jour la remplacent sur place.

### Premier lancement sous macOS

Miroar n'est pas notarisée par Apple, donc macOS refuse de l'ouvrir la première fois :

1. Ouvrez Miroar. macOS dit qu'il ne peut pas vérifier qu'elle est exempte de logiciels malveillants : cliquez sur **Terminé** (ou **OK**).
2. Ouvrez Réglages Système > **Confidentialité et sécurité**, descendez jusqu'à la section **Sécurité** : une ligne indique que Miroar a été bloquée. Cliquez sur **Ouvrir quand même**, puis confirmez avec votre mot de passe ou Touch ID.
3. Rouvrez Miroar et cliquez sur **Ouvrir**.

macOS ne le demande qu'une fois ; les mises à jour s'ouvrent sans cette étape. Le clic droit > Ouvrir ne suffit plus depuis macOS 15.

Deux autres questions de macOS, la première fois que Miroar se connecte :

- **"Miroar souhaite rechercher des appareils sur vos réseaux locaux et s'y connecter"** : cliquez sur **Autoriser**. Sans cela, le client ne peut pas joindre l'hôte. Pour changer d'avis plus tard : Réglages Système > Confidentialité et sécurité > **Réseau local** > Miroar.
- Si le coupe-feu de macOS est activé (Réglages Système > Réseau > Coupe-feu), il demande si Miroar peut accepter les connexions entrantes : cliquez sur **Autoriser**. L'image et le son arrivent en UDP.

## Appairer le client avec l'hôte

L'appairage se fait une fois par client : il prouve à l'hôte que ce client est bien le vôtre, et leur donne une clé commune qui chiffre tout ce qui suit (contrôle, image et son).

1. Lancez le serveur sur l'hôte.
2. Dans l'app Miroar du client, sous **Hôtes**, remplissez **Ajouter un hôte** : un **Nom** de votre choix et l'**Adresse IP** de l'hôte, puis cliquez sur **Ajouter**.
3. Cliquez sur **Regarder** sur le nouvel hôte. Le client demande un **code à 6 chiffres**.
4. Sur l'hôte, la console affiche `Pairing code to enter on the client: 123456`. Tapez-le sur le client et cliquez sur **Appairer**.

L'hôte est alors marqué **Appairé**, et les connexions suivantes passent directement à l'image. Un mauvais code est refusé : cliquez à nouveau sur **Regarder** pour obtenir un nouveau code.

## Regarder l'hôte

Cliquez sur **Regarder** sur un hôte appairé. Une fenêtre de flux séparée s'ouvre avec l'image et le son de l'hôte ; l'app indique **En cours** à côté de l'hôte.

- **Arrêter** dans l'app, ou la fermeture de la fenêtre du flux, met fin au flux.
- En plein écran, **Échap** quitte le plein écran. Aucune autre touche ne fait rien : les touches ne sont pas envoyées à l'hôte.
- **Statistiques sur le flux** (voir plus bas) affiche les cadences, le débit, la latence et les pertes par-dessus l'image.

## Réglages du client

La page **Réglages** s'applique au flux suivant : arrêtez puis regardez à nouveau pour utiliser les nouvelles valeurs.

### Flux vidéo

| Réglage | Ce qu'il fait |
|---|---|
| **Définition** | La taille du flux demandée à l'hôte. Aujourd'hui, l'hôte envoie son écran à sa propre définition. |
| **Images par seconde** | Jusqu'à 165. L'hôte ne peut pas envoyer plus d'images que son écran n'en affiche : réglez l'écran de l'hôte à 165 Hz pour avoir 165 i/s. |
| **Couleur** | **4:4:4** garde le texte et les traits fins nets (conseillé). **4:2:0** est plus léger pour le réseau et le décodeur, avec un texte coloré plus flou. |
| **Profondeur** | **10 bits** (conseillé : dégradés plus doux, indispensable pour le HDR) ou 8 bits. |
| **HDR** | Demande le HDR. L'hôte n'envoie du HDR que si son écran est en HDR dans Windows (Paramètres > Système > Affichage > **Utiliser le HDR**) ; sinon le flux reste en SDR. |
| **Crête HDR annoncée** | La luminosité de crête annoncée à macOS pour l'image HDR, 1000 nits par défaut. Les hautes lumières jusqu'à la crête de votre écran sont affichées telles quelles ; macOS compresse les plus fortes pour garder leurs nuances. Si les hautes lumières paraissent ternes ou écrêtées, essayez une valeur proche de la crête de l'écran de l'hôte. |
| **Débit** | De 20 à 1000 Mbit/s, 500 par défaut. Plus il est haut, plus l'image est proche de l'original, mais il faut un réseau rapide et filaire. En Wi-Fi, commencez vers 100 à 150 Mbit/s. L'hôte peut le plafonner (voir [Réglages de l'hôte](#réglages-de-lhôte)). |

La ligne sous ces réglages indique ce que le décodeur de ce client sait traiter. Si un réglage va au-delà, l'app le signale et l'hôte baisse la cadence pour s'y adapter. **Valeurs par défaut** remet les valeurs d'origine.

### Fenêtre du flux

| Réglage | Ce qu'il fait |
|---|---|
| **Présentation** | **Fenêtre** : une fenêtre normale, avec barre de titre. **Sans barre de titre** : seule l'image de l'hôte est visible, pratique pour poser un flux large (3840 × 1080 par exemple) sur une moitié d'un grand écran. **Plein écran** : l'image remplit l'écran. |
| **Position** | **Dernière position** (par défaut) : la fenêtre s'ouvre là où vous l'avez laissée, retenue séparément pour chaque présentation. **Centre**, **Moitié haute**, **Moitié basse** : la fenêtre est placée là sur l'écran, aux proportions du flux. |
| **Statistiques sur le flux** | Affiche les statistiques par-dessus l'image. |
| **Son de l'hôte** | Joue le son de l'hôte sur le client. Désactivez-le pour regarder sans le son. |

### Interface

**Langue** : français, anglais, ou celle du système.

## Réglages de l'hôte

Les réglages de l'hôte sont dans `miroar-server.toml`, à côté de `miroar-server.exe`. Ouvrez-le avec le Bloc-notes, changez une valeur, enregistrez, puis relancez le serveur. Une ligne absente garde sa valeur par défaut.

| Réglage | Par défaut | Ce qu'il fait |
|---|---|---|
| `port` | `47300` | Port TCP auquel le client se connecte. Si vous le changez, autorisez le nouveau port dans le pare-feu. |
| `name` | le nom de l'ordinateur | Nom que l'hôte se donne dans ses journaux. |
| `display` | `0` | Écran à capturer : `0` pour le premier, `1` pour le deuxième, dans l'ordre de Windows. |
| `max_bitrate_kbps` | `1000000` | Débit le plus haut qu'un client peut demander, en kbit/s (1 000 000 = 1000 Mbit/s). |
| `audio` | `true` | Envoie le son de l'ordinateur (ce qui sort sur la sortie par défaut). |
| `auto_update` | `true` | Installe les nouvelles versions tout seul (voir [Mises à jour](#mises-à-jour)). |
| `test_pattern` | `false` | Envoie une mire à la place de l'écran (voir [Dépannage](#dépannage)). |

## Mises à jour

Les deux côtés cherchent une nouvelle version 30 secondes après leur démarrage, puis toutes les six heures, parmi les [versions publiées](https://github.com/StarbreakersNet/miroar/releases) de ce dépôt. Une nouvelle version est téléchargée en arrière-plan et vérifiée avant d'être installée.

- **Client** : quand une version est prête, un bouton apparaît sous le menu, et la carte **Mises à jour** des réglages l'indique. Cliquez sur **Redémarrer pour installer**, sinon la mise à jour s'installe quand vous quittez Miroar. La carte montre aussi ce qui change : les nouveautés de la version à venir, sinon celles de la version installée. **Rechercher maintenant** cherche une version tout de suite.
- **Hôte** : la mise à jour s'installe dès qu'aucun client ne regarde, et le serveur redémarre tout seul. Votre `miroar-server.toml` est conservé. Mettez `auto_update = false` pour mettre à jour à la main.

Le client et l'hôte doivent avoir la même version. Si l'un s'est mis à jour avant l'autre, l'app indique que le serveur n'a pas la même version : attendez que l'hôte se mette à jour (il le fait dès que personne ne regarde), ou mettez-le à jour à la main depuis la page des versions publiées.

## Journaux

La page **Journaux** de l'app montre ce que Miroar a enregistré, en deux onglets :

- **Client** : les journaux de ce Mac.
- **Hôte** : les journaux de l'hôte que vous regardez, lus sur l'hôte à la demande. Regardez un hôte pour les voir.

Filtrez par niveau (erreurs, avertissements, infos, débogage), cherchez un mot, **Suivez** les nouvelles lignes à mesure qu'elles arrivent, chargez les lignes **Plus anciennes**, et **Copiez** les lignes affichées pour les partager quand vous signalez un problème.

Les fichiers de journaux sont gardés, un par jour :

- Client : `~/Library/Logs/Miroar` (dans le Finder : Aller > Aller au dossier…).
- Hôte : `%LOCALAPPDATA%\Miroar\logs` (à taper dans la barre d'adresse de l'Explorateur de fichiers).

## Dépannage

### Le client ne joint pas l'hôte

"Impossible de joindre … le serveur Miroar tourne-t-il ?" :

1. Vérifiez que la console du serveur est ouverte sur l'hôte et affiche `listening on port 47300`.
2. Comparez l'adresse IP tapée avec celle de l'hôte (voir [Prérequis](#réseau)).
3. Vérifiez que le réseau est **privé** dans Windows et que le pare-feu autorise `miroar-server` (voir [Premier lancement sous Windows](#premier-lancement-sous-windows)).
4. Sur le client, vérifiez Réglages Système > Confidentialité et sécurité > **Réseau local** : Miroar doit être activée.
5. Par un VPN : l'hôte et le client doivent voir l'adresse l'un de l'autre (le VPN doit router entre eux).

### La fenêtre reste noire

- Le **contenu protégé** (DRM) est noir, c'est voulu : voir [Ce que fait Miroar, et ce qu'il ne fait pas](#ce-que-fait-miroar-et-ce-quil-ne-fait-pas).
- Les **statistiques** disent où ça bloque : si des images arrivent mais qu'aucune n'est décodée, regardez les journaux du client ; si l'hôte affiche 0 image encodée, lancez `--check` sur l'hôte.
- **L'écran de verrouillage de Windows** et les demandes d'administrateur (contrôle de compte d'utilisateur) ne peuvent pas être capturés : l'image se fige, puis revient une fois de retour sur le bureau.
- Un jeu en **plein écran exclusif** peut arrêter la capture : choisissez **fenêtré sans bordure** (ou "plein écran fenêtré") dans les options d'affichage du jeu.

### Tester sans capture

Pour vérifier le réseau, l'appairage et le son sans l'écran ni la carte NVIDIA, lancez le serveur avec une mire :

```
.\miroar-server.exe --test-pattern
```

La fenêtre du flux reste noire (la mire n'est pas une vidéo que le Mac sait décoder), mais les statistiques bougent et le son est joué. Si cela marche et que le vrai flux ne marche pas, le problème est du côté de la capture ou de l'encodage sur l'hôte : lancez `--check`.

### Le flux s'arrête tout seul

Changer la **définition** de l'écran de l'hôte, ou activer ou désactiver le **HDR** dans Windows, met fin au flux : cliquez à nouveau sur **Regarder**.

### Saccades, artefacts ou craquements

- Regardez **Images perdues / réparées** dans les statistiques. Des pertes veulent dire que le réseau ne suit pas : baissez le **Débit**, préférez un câble au Wi-Fi, ou vérifiez les câbles et le switch entre les deux.
- Une cadence **hôte** basse quand le bureau est immobile est normale : Windows ne produit une image que quand quelque chose change à l'écran.
- Craquements du son : regardez **Coupures du son** dans les statistiques et copiez les journaux des deux côtés (page Journaux) quand vous signalez le problème.

### Appairage

- "Ce client n'est plus appairé" ou "Échec de l'authentification" : l'hôte a oublié ce client (ou l'inverse). Cliquez à nouveau sur **Regarder** et tapez le nouveau code.
- "… diffuse déjà vers un autre client" : arrêtez d'abord l'autre client.

### Signaler un problème

Ouvrez une [issue](https://github.com/StarbreakersNet/miroar/issues) avec la version des deux côtés (Réglages > Mises à jour sur le client, la ligne `Miroar host … started` dans la console de l'hôte), ce que vous avez fait, et les lignes copiées depuis la page Journaux (les deux onglets).

## Désinstaller Miroar

- **Client** : quittez Miroar et mettez `Miroar.app` à la corbeille. Ses réglages et ses hôtes appairés sont dans `~/Library/Application Support/Miroar`, ses journaux dans `~/Library/Logs/Miroar`.
- **Hôte** : fermez le serveur et supprimez son dossier. Ses clients appairés sont dans `%APPDATA%\Miroar`, ses journaux dans `%LOCALAPPDATA%\Miroar\logs`.
- Pour oublier un client sans désinstaller : sur le client, **Retirez** l'hôte de la liste ; la connexion suivante demande un nouveau code.
