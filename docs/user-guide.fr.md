# Guide utilisateur de Miroar

*[English version](user-guide.md)*

Miroar affiche l'écran d'un **hôte** (un ordinateur sous Windows) sur un **client** (un Mac), sur votre réseau local, avec une faible latence et un texte net. Ce guide explique comment installer les deux côtés, les appairer, les réglages, les mises à jour et que faire quand quelque chose ne va pas.

## Sommaire

- [Ce que fait Miroar, et ce qu'il ne fait pas](#ce-que-fait-miroar-et-ce-quil-ne-fait-pas)
- [Prérequis](#prérequis)
- [Installer l'hôte](#installer-lhôte)
- [Installer le client](#installer-le-client)
- [Ajouter l'hôte sur le client](#ajouter-lhôte-sur-le-client)
- [Appairer le client avec l'hôte](#appairer-le-client-avec-lhôte)
- [Regarder l'hôte](#regarder-lhôte)
- [Commandes pour d'autres applications](#commandes-pour-dautres-applications)
- [Réglages du client](#réglages-du-client)
- [Réglages de l'hôte](#réglages-de-lhôte)
- [Mises à jour](#mises-à-jour)
- [Journaux](#journaux)
- [Dépannage](#dépannage)
- [Désinstaller Miroar](#désinstaller-miroar)

## Ce que fait Miroar, et ce qu'il ne fait pas

Miroar sert à **regarder** un écran, pas à piloter un ordinateur :

- **Visionnage seul.** Aucune entrée clavier, souris ou manette ne part du client vers l'hôte. Utilisez le clavier, la souris et les manettes de l'hôte ; le client ne fait qu'afficher l'image et jouer le son. Un outil qui partage le clavier et la souris entre les machines (Baskul…) peut prendre le relais d'un clic sur l'image : voir [Prendre le contrôle de l'hôte](#contrôle).
- **Le contenu protégé est noir.** Les vidéos protégées par DRM (services de streaming, certains lecteurs et jeux) sont masquées en noir par Windows dès que l'écran est capturé, comme dans tout outil de capture. Miroar ne contourne pas cette protection : regardez ces contenus directement sur le client.
- **Un client à la fois.** Pendant qu'un client regarde l'hôte, un autre client qui tente de se connecter apprend que l'hôte est occupé.
- **Réseau local d'abord.** L'hôte et le client doivent se joindre directement, sur le même réseau. Pour regarder depuis l'extérieur, reliez le client à votre réseau domestique par un VPN (WireGuard, Tailscale…) ; Miroar ne traverse pas les box et routeurs tout seul.

## Prérequis

### Hôte

- Windows 11 (64 bits).
- Une carte graphique avec un pilote récent :
  - **NVIDIA** (conseillée) : une GeForce GTX série 16, RTX série 20 ou plus récente encode le meilleur format (HEVC 4:4:4, 10 bits) ; une carte plus ancienne se replie sur ce qu'elle sait encoder.
  - **AMD** ou **Intel** (Iris Xe, Arc), **expérimentales** : pas encore essayées sur du vrai matériel. Les cartes AMD n'encodent que le HEVC 4:2:0 (texte coloré un peu moins net) ; les cartes Intel Arc encodent aussi le 4:4:4.
- L'écran à montrer branché et allumé : Miroar capture un vrai écran, à sa fréquence. Avec plusieurs écrans, vous choisissez lequel sur le client.
- Pour le HDR : un écran HDR, avec **Utiliser le HDR** activé dans Windows (Paramètres > Système > Affichage).

### Client

- Un Mac à puce Apple (M1 ou plus récent), sous macOS 13 Ventura ou plus récent.
- Pour 165 i/s : un écran qui tourne à 165 Hz. L'écran intégré d'un MacBook monte à 120 Hz.

### Réseau

- Une connexion **filaire** (Ethernet) des deux côtés est fortement conseillée : le flux utilise de 300 à 800 Mbit/s par défaut. En Wi-Fi, baissez le débit (voir [Réglages du client](#réglages-du-client)).
- Sur le même réseau local, le client trouve l'hôte tout seul. Par un VPN ou depuis un autre sous-réseau, vous tapez l'adresse IP de l'hôte : la page **État** de l'hôte l'affiche.

## Installer l'hôte

Sous Windows, Miroar est une app qui tourne dans la **zone de notification** (les icônes à côté de l'horloge).

1. Téléchargez `Miroar-Windows-Setup.exe` depuis la dernière [version publiée](https://github.com/StarbreakersNet/miroar/releases/latest).
2. Ouvrez-le et suivez les étapes (l'avertissement de Windows est expliqué dans [Premier lancement sous Windows](#premier-lancement-sous-windows)). Il installe Miroar pour vous seul, sans droits administrateur, dans `%LOCALAPPDATA%\Programs\Miroar`, avec un raccourci dans le menu Démarrer.
3. Sur la dernière page, laissez **Lancer Miroar** coché. La fenêtre de Miroar s'ouvre sur sa page **État**, et son icône apparaît dans la zone de notification.

Si vous utilisez déjà un `miroar.exe` extrait du zip, il n'y a rien à faire : il continue de se mettre à jour. Pour passer à la version installée, lancez l'installeur : il ferme Miroar et retrouve vos réglages et vos clients appairés. Vous pouvez ensuite supprimer l'ancien `miroar.exe`, et le pare-feu Windows peut reposer sa question.

Sans l'installeur : `Miroar-Windows.zip` contient `miroar.exe` seul. Extrayez-le d'abord, dans un dossier à vous : Miroar se met à jour tout seul et doit pouvoir écrire dans son dossier, ce qui exclut `C:\Program Files`.

Miroar démarre tout seul à l'ouverture de votre session Windows, caché dans la zone de notification (**L'hôte répond à partir de** > **À l'ouverture de session** dans **Réglages** > **Général**). Fermer la fenêtre laisse l'hôte en marche : les clients peuvent toujours le regarder. Pour rouvrir la fenêtre, cliquez sur l'icône (ou relancez `miroar.exe`) ; pour arrêter l'hôte, choisissez **Quitter** dans le menu de l'icône. Le menu indique aussi si l'hôte est prêt ou qui le regarde.

### Démarrer avec Windows, avant l'ouverture de session

Avec **L'hôte répond à partir de** > **Avec Windows** dans **Réglages** > **Général**, l'hôte tourne dès le démarrage de Windows : un client peut regarder l'écran de connexion, la connexion elle-même, l'écran de verrouillage et les demandes d'administrateur (UAC), et l'hôte reste en marche quand vous fermez votre session ou changez d'utilisateur. Miroar ne fait que montrer l'écran : pour taper votre mot de passe depuis le client, utilisez à côté une app de partage du clavier et de la souris.

- Windows demande une fois les **droits administrateur** (fenêtre UAC). Miroar s'installe alors comme service, copie `miroar.exe` dans `C:\Program Files\Miroar`, s'autorise dans le pare-feu sur les réseaux privés, y déplace vos réglages et vos clients appairés, puis redémarre. Ensuite, l'icône de la zone de notification n'est plus qu'une fenêtre sur l'hôte : **Quitter** ferme la fenêtre, pas l'hôte.
- **Appairer** un nouveau client demande une session ouverte : le code s'affiche dans la fenêtre, qui s'ouvre une fois connecté. Les clients déjà appairés regardent sans elle.
- Le service installe les mises à jour, dès qu'aucun client ne regarde, et la fenêtre suit.
- Pour revenir en arrière, choisissez **À l'ouverture de session** ou **À la main** : Windows redemande les droits administrateur, le service est retiré, et vos réglages et clients appairés reviennent dans votre session.

### Premier lancement sous Windows

- **"Windows a protégé votre ordinateur"** (SmartScreen) : Miroar n'est pas connu de SmartScreen. Cliquez sur **Informations complémentaires**, puis **Exécuter quand même**. Windows ne pose la question que pour le fichier téléchargé : les mises à jour automatiques démarrent sans cette étape.
- **Smart App Control** (Contrôle intelligent des applications), quand il est activé, peut bloquer Miroar sans bouton pour continuer, car Miroar n'est pas signée par un éditeur que Windows reconnaît. Il se trouve dans Sécurité Windows > Contrôle des applications et du navigateur > **Paramètres de Smart App Control**. Windows n'a pas d'exception pour une seule app : Miroar ne fonctionne qu'avec cette protection désactivée, qui ne couvre alors plus vos autres apps non plus. Avant de choisir, sachez que Windows 11 ne permet de la réactiver sans réinitialiser l'ordinateur que depuis la version 25H2 mise à jour en avril 2026.
- **Le pare-feu Windows** demande si Miroar peut communiquer sur les réseaux : autorisez-le sur les **réseaux privés**. Le client se connecte à l'hôte sur le port TCP **47300**, et le trouve sur le réseau local par mDNS (port UDP 5353).
- Votre réseau doit être **privé** dans Windows (Paramètres > Réseau et Internet > Ethernet ou Wi-Fi > **Type de profil réseau** > Privé). Sur un réseau public, le pare-feu bloque le client.

Si vous avez fermé la demande du pare-feu, autorisez l'application après coup : Sécurité Windows > Pare-feu et protection du réseau > **Autoriser une application via le pare-feu** > Modifier les paramètres > cochez `miroar` pour **Privé**.

### La page État

En haut, l'écran de l'hôte : son soleil est à l'horizon quand l'hôte est prêt, levé pendant qu'un client regarde, couché quand rien n'écoute.

- **Adresse à saisir sur le client** : l'adresse IP de l'hôte, pour un client qui ne le trouve pas tout seul. **Copier l'adresse** la copie.
- Si l'hôte est **Prêt**. S'il indique **N'écoute pas**, un autre programme utilise le port : fermez-le, ou changez le **Port** dans les réglages (section **Réseau**), puis cliquez sur **Réessayer**.
- Un avertissement quand Windows considère un des réseaux de l'hôte comme **public** : son pare-feu rejette alors les clients qui arrivent par lui, sauf si Miroar a été autorisée sur les réseaux publics. Passez ce réseau en privé (voir [Premier lancement sous Windows](#premier-lancement-sous-windows)).
- Pendant la diffusion : qui regarde, et l'essentiel des statistiques côté hôte. **Toutes les mesures** déplie le reste.
- **Clients appairés** : les clients autorisés à regarder, sous le nom d'appareil de leurs réglages système (mis à jour à chaque connexion). **Oublier** en retire un : s'il regarde, son flux s'arrête, et il devra s'appairer à nouveau avec un code.
- **Vérification du matériel** : avant la première connexion, cliquez sur **Vérifier**. Pendant quelques secondes, Miroar capture l'écran, l'encode et enregistre le son sans client, puis montre ce qui marche : l'encodeur et la carte graphique, le format qu'il peut envoyer (4:4:4 ou 4:2:0, 8 ou 10 bits, et pourquoi il a été abaissé), le HDR et le son. Le détail est aussi dans les journaux.

## Installer le client

1. Téléchargez `Miroar-macOS.dmg` depuis la dernière [version publiée](https://github.com/StarbreakersNet/miroar/releases/latest) et ouvrez-le.
2. Dans la fenêtre qui s'ouvre, glissez **Miroar** sur le dossier **Applications**. Laissez-la là : macOS donne l'accès au réseau plus sûrement aux apps rangées dans Applications, et les mises à jour la remplacent sur place.
3. Éjectez le disque **Miroar** dans le Finder, puis ouvrez Miroar depuis Applications. Ne l'ouvrez pas depuis la fenêtre du disque : elle ne pourrait pas se mettre à jour.

`Miroar-macOS.zip` contient la même app : c'est le fichier que téléchargent les mises à jour.

### Premier lancement sous macOS

Miroar n'est pas notarisée par Apple, donc macOS refuse de l'ouvrir la première fois :

1. Ouvrez Miroar. macOS dit qu'il ne peut pas vérifier qu'elle est exempte de logiciels malveillants : cliquez sur **Terminé** (ou **OK**).
2. Ouvrez Réglages Système > **Confidentialité et sécurité**, descendez jusqu'à la section **Sécurité** : une ligne indique que Miroar a été bloquée. Cliquez sur **Ouvrir quand même**, puis confirmez avec votre mot de passe ou Touch ID. Le bouton reste environ une heure après votre essai d'ouvrir Miroar : s'il n'y est plus, rouvrez Miroar.
3. Rouvrez Miroar et cliquez sur **Ouvrir**.

macOS ne le demande qu'une fois ; les mises à jour s'ouvrent sans cette étape. Le clic droit > Ouvrir ne suffit plus depuis macOS 15.

Deux autres questions de macOS, la première fois que Miroar se connecte :

- **"Miroar souhaite rechercher des appareils sur vos réseaux locaux et s'y connecter"** : cliquez sur **Autoriser**. Sans cela, le client ne peut pas joindre l'hôte. Pour changer d'avis plus tard : Réglages Système > Confidentialité et sécurité > **Réseau local** > Miroar.
- Si le coupe-feu de macOS est activé (Réglages Système > Réseau > Coupe-feu), il demande si Miroar peut accepter les connexions entrantes : cliquez sur **Autoriser**. L'image et le son arrivent en UDP.

## Ajouter l'hôte sur le client

Dans l'app Miroar du client, la page **Hôtes** liste, sous **Sur le réseau local**, les hôtes Miroar qu'elle entend et qui ne sont pas encore ajoutés. Cliquez sur **Ajouter** à côté du vôtre. S'il n'y est pas, cliquez sur l'icône **Rechercher à nouveau**, à côté du titre.

Si l'hôte n'y apparaît pas (par un VPN, sur un autre sous-réseau, ou avec **Visible sur le réseau local** désactivé sur l'hôte), ouvrez plutôt **Ajouter un hôte par son adresse** : un **Nom** de votre choix et l'**Adresse à saisir sur le client** affichée sur la page État de l'hôte, puis cliquez sur **Ajouter**.

Un hôte ajouté depuis le réseau local qui change d'adresse plus tard (nouvelle adresse donnée par la box, autre carte réseau) est retrouvé tout seul.

## Appairer le client avec l'hôte

L'appairage se fait une fois par client : il prouve à l'hôte que ce client est bien le vôtre, et leur donne une clé commune qui chiffre tout ce qui suit (contrôle, image et son).

1. Sur le client, cliquez sur **Appairer** sur l'hôte (un hôte pas encore appairé affiche **Appairer** au lieu de **Regarder**). La fenêtre du flux s'ouvre sur son étape **Appairage**, et la fenêtre de l'app revient pour demander un **code à 6 chiffres**.
2. Sur l'hôte, une fenêtre **Appairer un client** s'ouvre d'elle-même, même si Miroar était caché, et affiche le code. Si une autre application garde la main, le bouton de Miroar clignote dans la barre des tâches ; le code est aussi dans le menu de son icône de la zone de notification. Tapez-le sur le client et cliquez sur **Appairer**.

Si le client indique que l'hôte ne répond pas, aucun code ne s'affiche : le client n'a jamais joint l'hôte. Voir [Le client ne joint pas l'hôte](#le-client-ne-joint-pas-lhôte).

L'hôte affiche alors **Regarder** sur le client, et le client est listé dans **Clients appairés** sur l'hôte ; les connexions suivantes passent directement à l'image. Un code n'est valable que pour une demande : après un code incorrect, cliquez sur **Réessayer** dans la fenêtre du flux, ou sur **Regarder** dans l'app, pour en obtenir un nouveau. Après 5 codes incorrects d'affilée, l'hôte refuse l'appairage pendant 10 minutes.

## Regarder l'hôte

Chaque hôte ajouté est dessiné avec ses écrans, à leurs vraies proportions. Le soleil dit où il en est : à l'horizon, l'hôte est **Prêt** ; il se lève pendant la connexion et reste levé pendant le flux. Un hôte sans soleil n'a pas été vu sur le réseau local : il peut être éteint, ou joignable par un VPN. Pour retirer un hôte, ouvrez son menu **…**.

Cliquez sur **Regarder** sur un hôte appairé. La fenêtre du flux s'ouvre tout de suite, là où vous l'avez laissée, et la fenêtre de l'app s'efface. Jusqu'à l'arrivée de l'image et du son de l'hôte, la fenêtre du flux montre les étapes de la connexion : **Connexion à l'hôte**, **Appairage**, **Flux vidéo** et **Audio**. Chacune se montre un instant, même quand elle est immédiate ; une fois toutes terminées, le soleil est levé et le titre indique **Le flux est prêt**, juste avant l'image. **Annuler**, en bas à droite, arrête la connexion. En cas d'échec, la fenêtre du flux en donne la raison : **Réessayer** relance la connexion, **Fermer** ramène à l'app.

- **Arrêter**, dans l'app ou dans le menu de la fenêtre du flux, ou la fermeture de la fenêtre du flux, met fin au flux. La fenêtre de l'app revient alors, comme quand l'hôte arrête le flux.
- Quand la fenêtre du flux est rangée dans le Dock, cliquez sur l'icône de Miroar pour la retrouver, même si macOS place les fenêtres réduites dans l'icône de l'app.
- Quand la fenêtre du flux est ouverte, cliquez sur l'icône de Miroar dans le Dock pour retrouver la fenêtre de l'app : l'hôte indique **En cours**, et la page montre les statistiques du flux avec **Arrêter**. La refermer n'arrête pas le flux. Quand le flux a été lancé par une commande (`miroar watch`) avec la fenêtre de l'app fermée, Miroar se ferme à la fin du flux. **Quitter Miroar** (⌘Q) arrête tout.
- Le plein écran se quitte avec la pastille verte ou le menu **…** du bandeau, ou avec ⌃⌘F. **Échap** ne le quitte pas, et les touches ne sont pas envoyées à l'hôte.
- **Écran** : quand l'hôte a plusieurs écrans, ils apparaissent tous sur sa carte (après une première connexion). Cliquez sur celui à regarder, ou choisissez-le dans le menu d'une petite carte ; pendant le visionnage, le flux passe dessus tout de suite. Le choix est retenu pour chaque hôte.
- Pendant le visionnage, la carte de l'hôte montre la latence totale, sa dernière minute et le temps passé à chaque étape (**Encodage**, **Réseau**, **Décodage**, **Affichage**), puis les images, le débit et les pertes. **Toutes les mesures** déplie le reste, avec le format reçu et l'**Encodeur de l'hôte**. Sur les autres pages, une vignette en bas du menu rappelle le flux : cliquez dessus pour y revenir, ou arrêtez-le de là. Quand le format a été abaissé (4:2:0 au lieu de 4:4:4, 8 bits, SDR…), elle dit pourquoi sous **Format abaissé**. Les encodeurs AMD et Intel sont marqués **Expérimental**.
- **Statistiques sur le flux** (voir plus bas) affiche un panneau en haut à gauche de l'image : la qualité de la connexion et sa latence en grand, puis les images, le débit, les pertes et le son. Avec **Statistiques détaillées**, il affiche plutôt toutes les mesures, étape par étape : **Hôte**, **Lien**, **Client** et **Son**. Ce qui demande attention est en orange. La latence en grand est la latence totale : de l'image sur l'écran de l'hôte à la même image sur l'écran du client. Le panneau détaillé en montre les étapes : **Encodage** et **Envoi** sur l'hôte ; dans **Lien**, **Reçue après** (de l'écran de l'hôte à l'image reçue par le client), dont **Transfert** est le temps passé sur le réseau, plus court sur un réseau filaire plus rapide (2,5 ou 10 Gbit/s), et **Aller-retour** le trajet d'un petit message jusqu'à l'hôte et retour ; dans **Client**, **Décodage**, **Affichage**, qui comprend l'attente du prochain rafraîchissement de l'écran du client, et **Régularité**, l'écart moyen entre le rythme des images sur l'hôte et sur le client : plus il est petit, plus le mouvement est fluide.

### Le menu de la fenêtre du flux

Approchez le pointeur du haut de l'image, au centre : un bandeau apparaît par-dessus l'image, et se cache 2,5 secondes après que le pointeur l'a quitté. L'image ne déplace plus la fenêtre : faites glisser le nom de l'hôte, à gauche du bandeau, pour la déplacer (ou la barre de titre en **Fenêtre**). Le pointeur se cache sur le flux dès qu'il ne bouge plus.

- Les pastilles rouge, jaune et verte, en **Sans barre de titre** et en **Plein écran** : fermer la fenêtre (ce qui arrête le flux), la ranger dans le Dock, passer en plein écran ou en sortir, pour ce flux seulement.
- La pastille à côté du nom de l'hôte montre la qualité de la connexion et sa latence : **Excellente**, **Moyenne** ou **Mauvaise**.
- **Statistiques** affiche ou cache les statistiques sur l'image.
- **Recadrer** cache les bandes noires à gauche et à droite d'un jeu, et **Revenir à l'image entière** les remontre (voir [Bandes noires sur les côtés](#bandes-noires-sur-les-côtés)).
- **Masquer le bureau de l'hôte** ne laisse que les fenêtres de l'hôte, et **Afficher le bureau de l'hôte** ramène le bureau (voir [Les fenêtres de l'hôte sans son bureau](#les-fenêtres-de-lhôte-sans-son-bureau)).
- **Couper le son** et le curseur règlent le volume du flux, sans toucher à celui du client.
- **Contrôler**, quand une commande pour prendre le contrôle est réglée, la lance comme un clic sur l'image (voir [Prendre le contrôle de l'hôte](#contrôle)).
- **Reconnecter** relance la connexion à l'hôte. **Arrêter** met fin au flux, comme la fermeture de la fenêtre.
- **Plus d'options** (**…**) : **Prendre le contrôle de l'hôte** (⌘ ↩), quand une commande est réglée, **Présentation** (**Fenêtre**, **Sans barre de titre**, **Plein écran**, changée sans quitter le flux), **Toujours au premier plan**, qui garde le flux au-dessus des autres fenêtres, **Recadrage automatique**, **Replacer la fenêtre**, qui la remet là où elle s'est ouverte, et **Statistiques détaillées**, qui fait passer le panneau des statistiques de ses chiffres principaux à toutes les mesures (et l'affiche).
- **Réglages…** (⌘ ,), en bas du même menu, ouvre les réglages de l'app sans arrêter le flux. Fermer la fenêtre de l'app ne l'arrête pas non plus.

La présentation, les statistiques et leur détail, le volume, **Toujours au premier plan**, **Recadrage automatique** et le bureau masqué choisis ici sont gardés pour les flux suivants, comme les réglages. La pastille verte ne change pas la présentation gardée. En plein écran, la barre des menus de macOS reste cachée pour ne pas couvrir le bandeau. Dans une fenêtre étroite, le curseur du volume quitte le bandeau ; **Couper le son** reste.

### Bandes noires sur les côtés

Un jeu qui force le 16:9 sur un écran plus large laisse des bandes noires à sa gauche et à sa droite. Avec **Recadrage automatique** (activé par défaut), la fenêtre se resserre autour du jeu une seconde et demie après l'apparition des bandes : elles se ferment comme un rideau, le jeu ne bouge pas et la fenêtre garde sa hauteur. Une fenêtre partagée ne montre alors que le jeu. En plein écran, c'est le jeu qui s'agrandit.

- Dès que quelque chose s'affiche dans une bande cachée, une notification par exemple, la fenêtre reprend toute sa taille. Elle se resserre quelques secondes après que les bandes sont redevenues noires, et attend plus longtemps à chaque fois que cela se reproduit dans le même jeu.
- Seules des bandes noires et symétriques autour d'un format courant (4:3, 16:10, 16:9, 21:9…) sont recadrées, jamais le haut ni le bas. Un jeu qui affiche quelque chose en permanence dans une bande, comme un compteur d'images par seconde, n'est pas recadré tout seul.
- Le bouton **Recadrer** marche dans tous les cas, même avec **Recadrage automatique** désactivé : il reprend les dernières bandes trouvées pendant ce flux, sinon celles d'une image 16:9. Ce qui est déjà dans les bandes est ignoré ; toute nouveauté ramène quand même l'image entière. Votre choix dure jusqu'au prochain clic, ou jusqu'à ce qu'un autre jeu passe devant.
- La fenêtre reprend sa taille entière là où vous l'avez déplacée entre-temps, et c'est cette taille qui est retenue.
- L'hôte doit avoir Miroar 0.9.0 ou plus récent. Avec une version plus ancienne, seul le bouton **Recadrer** marche, en 16:9, et seul ce bouton ramène l'image entière.

### Les fenêtres de l'hôte sans son bureau

**Masquer le bureau de l'hôte** (désactivé par défaut) retire le fond d'écran et les icônes : les fenêtres de l'hôte semblent posées sur le bureau du client, et ce qui est derrière le flux se voit entre elles. La barre des tâches, les menus et les notifications s'affichent toujours.

- Un clic entre les fenêtres de l'hôte va à ce qui est derrière le flux. Les fenêtres de l'hôte restent toutes ensemble, devant celles du client ou derrière elles.
- Le menu de la fenêtre du flux vient toujours en haut de l'image, au centre : tout de suite au-dessus d'une fenêtre de l'hôte, après un court arrêt ailleurs. Des pointillés montrent alors les bords du flux entier.
- En **Fenêtre**, la barre de titre se cache aussi : déplacez la fenêtre avec le nom de l'hôte dans le menu, qui a les pastilles rouge, jaune et verte pendant ce temps.
- Avec **Contour de la fenêtre**, chaque fenêtre de l'hôte a une ombre et un fin contour.
- L'image entière revient d'elle-même pendant que l'hôte montre son écran de verrouillage ou une demande d'administrateur.
- Sans effet en plein écran. Une application qui partage la fenêtre du flux montre du noir à la place du bureau.
- Ce mode est **expérimental** : si le fond d'écran se voit encore au bord d'une fenêtre, ou s'il en manque un bout, ouvrez **Réglages avancés du bureau masqué** dans **Réglages > Fenêtre**. Le bord, l'arrondi et la marge pendant un déplacement s'y ajustent à l'œil, sur le flux en cours. L'hôte doit être en version 0.10.4 ou plus récente.
- L'hôte doit avoir Miroar 0.10.0 ou plus récent ; avec une version plus ancienne, le bouton le dit.

## Commandes pour d'autres applications

Raccourcis, Keyboard Maestro, Raycast ou un script peuvent lancer le visionnage d'un hôte sans ouvrir l'app, avec la commande `miroar` contenue dans l'app : `/Applications/Miroar.app/Contents/MacOS/miroar` sur macOS.

| Commande | Effet |
|---|---|
| `miroar watch Tour` | Regarde l'hôte nommé « Tour » (le nom affiché dans l'app, majuscules indifférentes), comme **Regarder**. Son adresse (`192.168.1.20`) ou son identifiant marchent aussi |
| `miroar watch Tour --window borderless` | Pareil, avec la fenêtre du flux `windowed` (avec barre de titre), `borderless` (sans barre de titre) ou `fullscreen` (plein écran), cette fois seulement |
| `miroar watch Tour --display 2` | Pareil, sur l'écran n° 2 de l'hôte (son numéro dans le menu **Écran**), ou `--display "Odyssey Ark"` par son nom, cette fois seulement |
| `miroar locate Tour --at 0.25,0.6` | Où se trouve ce point de l'hôte regardé sur l'écran du client (voir ci-dessous) |
| `miroar stop` | Arrête le visionnage |
| `miroar status` | Ce qui est regardé, une information par ligne (`running`, `watching`, `host`, `address`, `display`, `connecting`) |
| `miroar hosts` | Les hôtes enregistrés et ceux annoncés sur le réseau local, un par ligne : nom, adresse, `paired` (appairé), `unpaired` (pas appairé) ou `unsaved` (pas ajouté), `announced` (annoncé) ou `-` |

- `watch` lance Miroar s'il le faut (sans sa fenêtre) et attend que le flux s'affiche. Un hôte annoncé sur le réseau local mais pas encore ajouté est ajouté. Un hôte pas encore appairé affiche d'abord la fenêtre d'appairage.
- `locate` sert à un outil qui partage la souris : au retour de l'hôte, il peut remettre le curseur au même point de l'image. `--at` prend un point de l'écran de l'hôte, de 0 à 1 depuis le coin haut gauche, et `--display` dit de quel écran il s'agit. L'hôte peut être désigné par son nom pour les commandes (voir [Contrôle](#contrôle)) ; un hôte ou un écran vide désigne celui qui est regardé. La réponse tient en une ligne, `X,Y ÉCRAN` : la position sur l'écran du client, comptée de la même façon, puis le numéro de cet écran. Sans réponse, le code de sortie vaut 1 : rien n'est regardé, autre hôte ou autre écran, fenêtre du flux fermée, réduite ou recouverte, ou point coupé de l'image. Un point situé dans une bande cachée par le recadrage donne le bord de l'image le plus proche. Miroar ne déplace jamais le curseur lui-même. La commande est à copier dans **Réglages** > **Contrôle**, avec le chemin de Miroar.
- Quand une commande échoue (hôte inconnu, injoignable…), la raison s'écrit sur la sortie d'erreur et le code de sortie vaut 1 ; sinon il vaut 0. Les commandes et leurs réponses sont en anglais.
- `miroar --help` liste les commandes. Seul l'utilisateur qui lance Miroar peut lui envoyer des commandes.

## Réglages du client

Les réglages sont dans le menu latéral, sous **Réglages**, en quatre sections : **Flux**, **Fenêtre**, **Contrôle** et **Général**. Ils sont enregistrés au fur et à mesure. Ceux des trois premières sections s'appliquent au prochain **Regarder** : pendant un flux, la page le rappelle. Arrêtez puis regardez à nouveau pour utiliser les nouvelles valeurs.

### Flux

#### Flux vidéo

En haut de la carte, un dessin montre l'effet des réglages : la taille de l'image envoyée dans l'écran de l'hôte, les bandes du ciel en 8 bits, l'éclat du soleil en HDR. La loupe agrandit du texte : cliquez dessus pour comparer **4:4:4** et **4:2:0**. Dessous, la définition reçue, le temps entre deux images, la compression (combien de fois le flux est plus léger que l'image brute) et la part du décodeur de ce client que le flux occupe.

| Réglage | Ce qu'il fait |
|---|---|
| **Définition maximale** | **Native** (par défaut) : la définition de l'écran de l'hôte. Une taille plus petite (2560 × 1440, 1920 × 1080…) : un écran de l'hôte plus grand est réduit par l'hôte avant l'envoi, en gardant ses proportions. Moins de débit et de travail pour le client, image plus douce. Jamais agrandi : le client l'adapte avec **Adaptation de l'image**. |
| **Images par seconde** | Jusqu'à 165. L'hôte ne peut pas envoyer plus d'images que son écran n'en affiche : réglez l'écran de l'hôte à 165 Hz pour avoir 165 i/s. |
| **Couleur** | **4:4:4** garde le texte et les traits fins nets (conseillé). **4:2:0** est plus léger pour le réseau et le décodeur, avec un texte coloré plus flou. |
| **Profondeur** | **10 bits** (conseillé : dégradés plus doux, indispensable pour le HDR) ou 8 bits. |
| **HDR** | Demande le HDR. L'hôte n'envoie du HDR que si son écran est en HDR dans Windows (Paramètres > Système > Affichage > **Utiliser le HDR**) ; sinon le flux reste en SDR. |
| **Crête HDR annoncée** | La luminosité de crête annoncée à macOS pour l'image HDR, 1000 nits par défaut. Les hautes lumières jusqu'à la crête de votre écran sont affichées telles quelles ; macOS compresse les plus fortes pour garder leurs nuances. Si les hautes lumières paraissent ternes ou écrêtées, essayez une valeur proche de la crête de l'écran de l'hôte. |
| **Débit** | De 20 à 1000 Mbit/s, 500 par défaut. Plus il est haut, plus l'image est proche de l'original, mais il faut un réseau rapide et filaire. En Wi-Fi, commencez vers 100 à 150 Mbit/s. L'hôte peut le plafonner (voir [Réglages de l'hôte](#réglages-de-lhôte)). |

La ligne sous **Images par seconde** indique ce que le décodeur de ce client sait traiter. Si un réglage va au-delà, l'app le signale et l'hôte baisse la cadence pour s'y adapter. **Valeurs par défaut** remet les valeurs d'origine de cette carte.

#### Son et réseau

**Son de l'hôte** : joue le son de l'hôte sur le client. Désactivez-le pour regarder sans le son.

**Interface réseau** : **Automatique** (par défaut) laisse le système choisir le chemin vers l'hôte. Choisissez une interface (un câble direct vers l'hôte, un VPN…) pour imposer le passage du flux par elle, même si une autre route existe. La liste montre chaque interface avec ses adresses ; une interface disparue est marquée *absente*. Avec une interface choisie, un hôte trouvé sur le réseau local est joint à l'adresse qu'il annonce sur cette interface. L'hôte doit avoir une adresse joignable par elle : sinon l'app indique que l'interface ne peut pas joindre l'hôte.

### Fenêtre

En haut de la page, un dessin de l'écran de ce client montre où la fenêtre s'ouvrira et comment l'image la remplira. Cliquez dans la partie haute, au milieu ou en bas pour choisir la **Position**.

| Réglage | Ce qu'il fait |
|---|---|
| **Présentation** | **Fenêtre** : une fenêtre normale, avec barre de titre. **Sans barre de titre** : seule l'image de l'hôte est visible, pratique pour poser un flux large (3840 × 1080 par exemple) sur une moitié d'un grand écran. **Plein écran** : l'image remplit l'écran. |
| **Position** | **Dernière position** (par défaut) : la fenêtre s'ouvre là où vous l'avez laissée, retenue séparément pour chaque présentation. Avec **Échelle entière** et **1:1**, seule la position est reprise : la taille suit les pixels du flux. **Centre**, **Moitié haute**, **Moitié basse** : la fenêtre est placée là sur l'écran. |
| **Adaptation de l'image** | **Échelle entière** (par défaut) : chaque pixel de l'hôte devient 1, 2, 3… pixels entiers de l'écran, sans flou (une image 1080p sur un écran 4K : ×2), bandes noires autour. **Ajuster** : l'image entière, aussi grande que possible, avec des bandes noires si les proportions diffèrent ; la fenêtre garde les proportions du flux. **Remplir** : l'image couvre toute la fenêtre, les bords qui dépassent sont coupés. **Étirer** : l'image couvre toute la fenêtre en se déformant. **1:1** : un pixel de l'hôte pour un pixel de l'écran, bords coupés si l'image est plus grande que la fenêtre. |
| **Statistiques sur le flux** | Affiche les statistiques par-dessus l'image. |
| **Statistiques détaillées** | Désactivé par défaut. Le panneau des statistiques affiche toutes les mesures, de l'hôte au client, au lieu des principales. |
| **Recadrage automatique** | Activé par défaut. Quand un jeu laisse des bandes noires à gauche et à droite, la fenêtre se resserre autour de lui, puis reprend sa taille dès que quelque chose s'y affiche (voir [Bandes noires sur les côtés](#bandes-noires-sur-les-côtés)). |
| **Masquer le bureau de l'hôte** | Désactivé par défaut. On ne voit que les fenêtres, la barre des tâches, les menus et les notifications de l'hôte, par-dessus ce qui est derrière le flux (voir [Les fenêtres de l'hôte sans son bureau](#les-fenêtres-de-lhôte-sans-son-bureau)). |
| **Réglages avancés du bureau masqué** | Repliés par défaut. La découpe des fenêtres, des menus et des panneaux de l'hôte, appliquée tout de suite au flux en cours ; **Valeurs par défaut** les remet à l'origine. |
| **Contour de la fenêtre** | Activé par défaut. En **Sans barre de titre**, le flux garde l'ombre et le fin contour des autres fenêtres : il s'aligne sur elles au pixel près. Désactivez-le pour n'avoir que l'image, sans rien autour. |
| **Pause une fois le flux prêt** | 1 s par défaut. Une fois toutes ses étapes terminées, l'animation de connexion reste ce temps avant de laisser place au flux. Réglez 0 pour voir le flux juste après la dernière étape. |

### Contrôle

Miroar n'envoie ni clavier ni souris à l'hôte. Il peut en revanche lancer une commande quand vous cliquez sur l'image, pour qu'un outil de partage du clavier et de la souris (Baskul, un script, Raccourcis…) les fasse passer sur l'hôte regardé.

La ligne d'horizon montre les quatre moments d'un flux : **Flux démarré**, **Contrôle pris**, **Contrôle rendu** et **Flux arrêté**. Un soleil se lève sur ceux qui ont une commande. Cliquez sur un moment pour voir et changer sa commande.

| Réglage | Ce qu'il fait |
|---|---|
| **Déclencheur sur l'image** | **Clic** (par défaut) : un clic sur l'image, sans ⌘, ⌃, ⌥ ni ⇧. **Double-clic**, **⌥ clic**, ou **Aucun** : l'image ne réagit plus aux clics. Le bouton **Contrôler** du bandeau et ⌘ ↩ marchent toujours. |
| **Commande pour prendre le contrôle** | Lancée au clic, au bouton **Contrôler** ou à ⌘ ↩. Une seule à la fois, puis une seconde de pause : des clics répétés ne la lancent pas plusieurs fois. |
| **Commande pour rendre le contrôle** | Lancée à la fin du flux (arrêt, coupure, fenêtre fermée), si le contrôle a été pris pendant ce flux, pour ne pas garder la main sur un hôte qui n'est plus visible. Pendant le flux, revenez sur le client avec le raccourci de votre outil. |
| **Nom des hôtes pour les commandes** | Le nom de chaque hôte pour l'outil, s'il le connaît sous un autre nom (avec Baskul : le nom de l'hôte affiché dans Baskul). Vide : le nom de l'hôte. |
| **Commande au début du flux**, **Commande à la fin du flux** | Lancées au début et à la fin de chaque flux. |

**Remplir pour Baskul** règle les deux commandes pour Baskul, que l'hôte y soit la machine principale ou une pilotée : `baskul switch "$MIROAR_HOST_ALIAS" --at "$MIROAR_X,$MIROAR_Y" --display "$MIROAR_DISPLAY" --no-bubble` pour prendre le contrôle, `baskul switch here` pour le rendre. Le curseur arrive sur l'hôte là où vous avez cliqué dans l'image ; avec le bouton **Contrôler** ou ⌘ ↩, il reprend là où il était. Miroar cherche Baskul sur le client et écrit son chemin complet, même dans un sous-dossier d'Applications ; s'il ne le trouve pas, il le dit et met `/Applications/Baskul.app`. Si vous déplacez Baskul ensuite, cliquez à nouveau sur le bouton. Il faut Baskul 0.10.0 ou plus récent, sur toutes vos machines. Des commandes remplies avec une version précédente de Miroar ne changent pas toutes seules : cliquez à nouveau sur **Remplir pour Baskul** pour que le curseur arrive au point cliqué.

**Au retour de l'hôte** donne la commande qui dit où remettre le curseur : quand vous revenez de l'hôte, il peut réapparaître au même point de l'image, dans la fenêtre du flux, au lieu de reprendre sa dernière position sur le client. Elle convient à tout outil de partage du clavier et de la souris capable de lancer une commande au retour et d'utiliser sa réponse. C'est cet outil qui déplace le curseur, jamais Miroar. Dépliez **Avec un autre outil** et remplacez `HÔTE`, `X,Y` et `ÉCRAN` par ce que l'outil connaît de l'endroit quitté ; le format complet est dans [Commandes pour d'autres applications](#commandes-pour-dautres-applications). La commande contient le chemin de Miroar : si vous déplacez l'application, copiez-la à nouveau.

Par exemple, pour Baskul, la commande est déjà remplie : cliquez sur **Copier** sous **Exemple : Baskul**, puis collez-la une seule fois dans Baskul, sur le client : **Réglages**, **Avancé**, **Point d'arrivée du curseur**. Il faut une version de Baskul plus récente que la 0.10.0, sur toutes vos machines. Quand le point n'est pas visible (rien n'est regardé, fenêtre réduite ou recouverte), Baskul laisse le curseur à sa dernière position.

**Tester** lance la commande tout de suite avec l'hôte regardé, sinon le premier hôte, et affiche son résultat.

- Les commandes passent par votre shell de session (zsh, avec votre `PATH`), en arrière-plan, et sont arrêtées au bout de 5 secondes. Leur sortie va dans les journaux du client. Quand une commande échoue, un message apparaît en haut de la fenêtre du flux, avec la première ligne de son erreur.
- Les informations sur l'hôte arrivent par variables d'environnement, jamais collées dans la commande : `MIROAR_EVENT`, `MIROAR_TRIGGER`, `MIROAR_HOST_NAME`, `MIROAR_HOST_ALIAS`, `MIROAR_HOST_ID`, `MIROAR_HOST_ADDRESS`, `MIROAR_DISPLAY`, et `MIROAR_X` et `MIROAR_Y`, la position du clic dans l'image, de 0 à 1 depuis le coin haut gauche. Un nom d'hôte ne peut donc rien exécuter. La liste complète est en bas de la section, sous **Variables disponibles**.
- Le clic ne gêne pas la fenêtre : elle se déplace par le nom de l'hôte dans le bandeau et se redimensionne par ses bords. Les clics dans la zone du bandeau, pendant la connexion, avec ⌘, ⌃ ou ⇧, ou les glissés, ne lancent rien. Pour seulement passer la fenêtre devant les autres, cliquez sur son bandeau.
- Seuls ces réglages règlent les commandes : ni l'hôte ni la commande `miroar` ne peuvent les changer.

### Général

**Langue** : **Système** (celle du système), **Français** ou **English**.

**Tout réinitialiser** remet les réglages du flux et de la fenêtre à leurs valeurs d'origine ; les hôtes ajoutés, les commandes et la langue sont gardés.

En haut de la page, la version installée, les mises à jour et le **Canal de mise à jour** : voir [Mises à jour](#mises-à-jour).

## Réglages de l'hôte

Sur l'hôte, les réglages sont dans le menu latéral, sous **Réglages**, en trois sections : **Diffusion**, **Réseau** et **Général**. Les modifications sont gardées quand vous passez d'une section à l'autre, et perdues si vous quittez les réglages sans enregistrer. Dès qu'un réglage change, la barre en bas de la fenêtre propose **Annuler** et **Enregistrer** ; elle reste en vue sur les trois sections. Cliquez sur **Enregistrer** pour les appliquer tous : le port, la visibilité et l'interface réseau changent tout de suite, le débit et le son s'appliquent à la prochaine diffusion. **Valeurs par défaut** remplit les trois sections avec les valeurs d'origine, appliquées quand vous cliquez sur **Enregistrer**.

### Diffusion

Le dessin montre ce qui part de l'hôte vers le client : la largeur du lien est le débit maximum, sa partie claire le débit demandé par le client qui regarde, et la ligne du dessous est le son. Cliquez sur l'écran de l'hôte pour passer à la mire de test et en revenir.

| Réglage | Par défaut | Ce qu'il fait |
|---|---|---|
| **Débit maximum** | 1000 Mbit/s | Débit le plus haut qu'un client peut demander. |
| **Son de l'hôte** | activé | Envoie le son de l'ordinateur (ce qui sort sur la sortie par défaut). |
| **Mire de test (sans capture)** | désactivé | Envoie une mire à la place de l'écran (voir [Dépannage](#dépannage)). |

### Réseau

En haut de la page, ce que voient les clients : le nom de l'hôte, s'ils le trouvent tout seuls, et l'adresse à taper sinon, avec un bouton pour la copier.

| Réglage | Par défaut | Ce qu'il fait |
|---|---|---|
| **Nom montré aux clients** | le nom de l'ordinateur | Nom sous lequel les clients trouvent l'hôte sur le réseau local. |
| **Visible sur le réseau local** | activé | Les clients trouvent l'hôte sans taper son adresse. |
| **Port** | `47300` | Port TCP auquel les clients se connectent. Si vous le changez, autorisez le nouveau port dans le pare-feu, et ajoutez `:port` après l'adresse sur un client qui la tape. |
| **Interface réseau** | Automatique | **Automatique** : les clients se connectent par n'importe quelle interface. Choisissez-en une (un câble direct vers le client, un VPN…) pour n'accepter que les clients arrivés par elle et n'annoncer l'hôte que là ; le flux repart par elle. Si cette interface disparaît (câble débranché, VPN coupé), la page État le signale et aucun client ne peut se connecter avant son retour ou le choix d'**Automatique**. |

### Général

| Réglage | Par défaut | Ce qu'il fait |
|---|---|---|
| **L'hôte répond à partir de** | À l'ouverture de session | **À l'ouverture de session** : lance Miroar, caché dans la zone de notification, à l'ouverture de votre session Windows. **Avec Windows** : l'hôte tourne dès l'écran de connexion, comme service (voir [Démarrer avec Windows, avant l'ouverture de session](#démarrer-avec-windows-avant-louverture-de-session)). **À la main** : Miroar ne tourne que quand vous le lancez. |
| **Installer les mises à jour automatiquement** | activé | Installe les nouvelles versions toutes seules (voir [Mises à jour](#mises-à-jour)). |

La section **Général** contient aussi la version installée, les mises à jour avec leur **Canal de mise à jour** (appliqué tout de suite, sans **Enregistrer**), et la **Langue**. L'écran à regarder se choisit sur le client.

## Mises à jour

Les deux côtés cherchent une nouvelle version 30 secondes après leur démarrage, puis toutes les six heures, parmi les [versions publiées](https://github.com/StarbreakersNet/miroar/releases) de ce dépôt. Une nouvelle version est téléchargée en arrière-plan et vérifiée avant d'être installée.

- **Client** : quand une version est prête, un bouton apparaît sous le menu, et la carte **Miroar sur ce client** (**Réglages** > **Général**) l'indique ; son soleil se lève pendant le téléchargement. Cliquez sur **Redémarrer pour installer**, sinon la mise à jour s'installe quand vous quittez Miroar. La carte montre aussi ce qui change : les nouveautés de la version à venir, sinon celles de la version installée, dans la langue de l'app. Les notes antérieures à la traduction restent en anglais. **Rechercher maintenant** cherche une version tout de suite.
- **Hôte** : la mise à jour s'installe dès qu'aucun client ne regarde, et Miroar redémarre dans la zone de notification. Vos réglages et vos clients appairés sont conservés. Désactivez **Installer les mises à jour automatiquement** pour installer à la main, avec **Redémarrer pour installer** sur la carte **Miroar sur cet hôte** (refusé pendant qu'un client regarde).

### Canal de mise à jour

**Réglages** > **Général** > **Canal de mise à jour**, sur le client et sur l'hôte, dit quelles versions Miroar installe :

| Canal | Ce que vous recevez |
|---|---|
| **Stable** | Les versions déjà essayées en beta. À garder si vous ne voulez pas de surprise. |
| **Beta** | Les nouveautés en avance, avec des défauts possibles, et aussi les versions stables. |
| **Alpha** | Des essais qui peuvent ne pas marcher du tout, et tout ce que reçoivent les autres canaux. Une alpha peut empêcher l'app de démarrer : il faudrait alors réinstaller la version stable à la main. Miroar demande une confirmation. |

Une beta ou une alpha affiche son nom à côté de son numéro, par exemple **0.12.0** `beta 2`. Changer de canal lance une recherche tout de suite ; une version trouvée sur le canal précédent et pas encore installée est abandonnée : choisir **Beta** puis de nouveau **Stable** n'installe donc rien.

Quand vous quittez **Beta** ou **Alpha**, vous gardez la version installée jusqu'à ce que votre canal en ait une plus récente. Pour la quitter tout de suite, cliquez sur **Revenir à la … maintenant** : Miroar télécharge cette version, l'installe et redémarre, en gardant vos réglages et vos appairages. Sur l'hôte, c'est refusé pendant qu'un client regarde. Miroar ne revient jamais avant la 0.11.0.

Si une version ne démarre plus, téléchargez la dernière stable depuis la [page des versions publiées](https://github.com/StarbreakersNet/miroar/releases/latest) et installez-la par-dessus celle en place, comme pour une première installation.

### Mettre à jour l'hôte depuis le client

Pendant que vous regardez un hôte, inutile d'arrêter pour le mettre à jour. Quand une nouvelle version est prête sur l'hôte, la carte du flux de la page **Hôtes** l'indique (le bouton sous le menu y mène aussi), tout comme la section **Général** des réglages du client :

- **Mettre à jour l'hôte** l'installe sur l'hôte. Le flux s'arrête pendant le redémarrage de l'hôte, le client affiche « … se met à jour », puis regarde de nouveau l'hôte tout seul, sur le même écran et dans le même mode de fenêtre. Cela prend quelques secondes, jusqu'à une minute pour un hôte démarré avec Windows. **Ne plus attendre** abandonne.
- **Tout mettre à jour**, quand le client a la même version prête : l'hôte s'installe d'abord, puis le client, et le nouveau client regarde de nouveau l'hôte dès qu'il revient.

Quand le client est sur un canal plus aventureux que l'hôte et a une version que l'hôte ne peut pas recevoir, la carte de l'hôte dans les réglages du client la propose : les mêmes boutons font alors passer l'hôte sur le canal du client, puis installent cette version. L'hôte ne change jamais de canal sans ce clic.

Quand le client trouve une nouvelle version en premier, il demande à l'hôte regardé de la chercher aussi. Un hôte ou un client antérieur à 0.4.0 ne le propose pas : mettez-le à jour une fois à la main, ou laissez-le se mettre à jour quand personne ne regarde.

Le client et l'hôte peuvent avoir des versions différentes, sur des canaux différents, tant qu'ils se comprennent. Quand ce n'est plus le cas, l'app dit lequel des deux est trop ancien : mettez celui-là à jour. L'hôte le fait tout seul dès que personne ne regarde, sinon mettez-le à jour à la main depuis la page des versions publiées.

## Journaux

La page **Journaux** de l'app montre ce que Miroar a enregistré. Sur l'hôte, elle montre les journaux de l'hôte lui-même. Sur le client, elle a deux onglets :

- **Client** : les journaux de ce Mac.
- **Hôte** : les journaux de l'hôte que vous regardez, lus sur l'hôte à la demande. Regardez un hôte pour les voir.

Filtrez par niveau (erreurs, avertissements, infos, débogage), cherchez un mot, **Suivez** les nouvelles lignes à mesure qu'elles arrivent, chargez les lignes **Plus anciennes**, et **Copiez** les lignes affichées pour les partager quand vous signalez un problème.

Les fichiers de journaux sont gardés, un par jour :

- Client : `~/Library/Logs/Miroar` (dans le Finder : Aller > Aller au dossier…).
- Hôte : `%LOCALAPPDATA%\Miroar\logs` (à taper dans la barre d'adresse de l'Explorateur de fichiers) ; `%ProgramData%\Miroar\logs` quand l'hôte démarre avec Windows, avec les fichiers `service-…` du service lui-même.

## Dépannage

### Le client ne joint pas l'hôte

"Impossible de joindre … le serveur Miroar tourne-t-il ?", ou "… ne répond pas : le pare-feu de l'hôte bloque sans doute Miroar" :

1. Vérifiez que Miroar tourne sur l'hôte (son icône dans la zone de notification) et que sa page État indique **Prêt**.
2. Si vous avez tapé l'adresse, comparez-la avec l'**Adresse à saisir sur le client** de la page État de l'hôte.
3. Vérifiez que le réseau est **privé** dans Windows et que le pare-feu autorise `miroar` (voir [Premier lancement sous Windows](#premier-lancement-sous-windows)). "Ne répond pas" vient presque toujours de là : la page État de l'hôte signale un réseau public. Le client peut quand même lister l'hôte sur le réseau local, puisque l'hôte s'annonce de lui-même.
4. Sur le client, vérifiez Réglages Système > Confidentialité et sécurité > **Réseau local** : Miroar doit être activée.
5. Par un VPN : l'hôte et le client doivent voir l'adresse l'un de l'autre (le VPN doit router entre eux).
6. Si une **Interface réseau** est choisie sur le client ou l'hôte, vérifiez que l'autre côté a une adresse joignable par elle, ou revenez à **Automatique**.

### La fenêtre reste noire

- Le **contenu protégé** (DRM) est noir, c'est voulu : voir [Ce que fait Miroar, et ce qu'il ne fait pas](#ce-que-fait-miroar-et-ce-quil-ne-fait-pas).
- Les **statistiques** disent où ça bloque : si des images arrivent mais qu'aucune n'est décodée, regardez les journaux du client ; si l'hôte affiche 0 image encodée, lancez la **Vérification du matériel** sur la page État de l'hôte.
- La carte de l'hôte sur le client grise un écran et indique **carte graphique non prise en charge** quand la souris passe dessus : cet écran est branché sur une carte avec laquelle Miroar ne sait pas encoder. Choisissez un autre écran, ou branchez-le sur la carte principale.
- **L'écran de verrouillage de Windows** et les demandes d'administrateur (contrôle de compte d'utilisateur) ne peuvent pas être capturés : l'image se fige, puis revient une fois de retour sur le bureau.
- Un jeu en **plein écran exclusif** peut arrêter la capture : choisissez **fenêtré sans bordure** (ou "plein écran fenêtré") dans les options d'affichage du jeu.

### Tester sans capture

Pour vérifier le réseau, l'appairage et le son sans l'écran ni la carte graphique, activez **Mire de test (sans capture)** dans les réglages de l'hôte (section **Diffusion**), puis regardez l'hôte. La fenêtre du flux reste noire (la mire n'est pas une vidéo que le Mac sait décoder), mais les statistiques bougent et le son est joué. Si cela marche et que le vrai flux ne marche pas, le problème est du côté de la capture ou de l'encodage sur l'hôte : lancez la **Vérification du matériel**. Désactivez la mire ensuite.

### Le flux s'arrête tout seul

Changer la **définition** de l'écran de l'hôte, ou activer ou désactiver le **HDR** dans Windows, met fin au flux : cliquez à nouveau sur **Regarder**.

### Saccades, artefacts ou craquements

- L'image prend du retard ou saccade de temps en temps : notez l'heure, puis cherchez les lignes **Latency over** dans les journaux du client. Il y en a une par minute pendant le visionnage, avec le temps de chaque étape, en moyenne et pour la pire seconde : l'hôte (**host**, capture et encodage), le réseau (**network**), le décodage (**decoding**) et l'affichage du client (**display**).
- Regardez **Images perdues / réparées** dans les statistiques. Des pertes veulent dire que le réseau ne suit pas : baissez le **Débit**, préférez un câble au Wi-Fi, ou vérifiez les câbles et le switch entre les deux. Avec un hôte NVIDIA, une image perdue est réparée par la suivante et l'image ne se fige que quelques millisecondes ; les hôtes AMD et Intel envoient à la place une image clé complète, ce qui peut se voir comme un court à-coup.
- Une cadence **hôte** basse quand le bureau est immobile est normale : Windows ne produit une image que quand quelque chose change à l'écran.
- Craquements du son : regardez **Coupures du son** et **Plus longue attente du son** dans les statistiques (aussi sous **Son** dans les statistiques détaillées sur le flux : **Manques** et **Écart max**), et copiez les journaux des deux côtés (page Journaux) quand vous signalez le problème. Une longue attente entre les arrivées désigne l'hôte ou le réseau, une longue attente entre les rendus le client. Pour chaque longue attente entre les arrivées, le journal du client indique l'âge du son et de la dernière image à leur arrivée, ce qui dit si l'hôte a retenu le son ou si tout le flux était en retard ; le journal de l'hôte signale le son lu ou envoyé en retard.

### Appairage

- "Ce client n'est plus appairé" : l'hôte a oublié ce client. Cliquez à nouveau sur **Regarder** et tapez le nouveau code.
- "Échec de l'authentification" : l'hôte et ce client n'ont plus le même appairage, ou un autre appareil répond à l'adresse de l'hôte. Vérifiez l'adresse affichée sur la page État de l'hôte. Si c'est la bonne, sur le client, **Retirez** l'hôte de la liste, ajoutez-le à nouveau et tapez le nouveau code.
- "… refuse l'appairage pour l'instant" : trop de codes incorrects, ou un autre appairage en cours. Attendez quelques minutes.
- "… diffuse déjà vers un autre client" : arrêtez d'abord l'autre client. Un client disparu sans s'arrêter (réseau coupé, Mac en veille) libère l'hôte au bout de 15 secondes.
- Un hôte trouvé sur le réseau local affiche "Version … incompatible" : mettez à jour le plus ancien des deux.

### Signaler un problème

Ouvrez une [issue](https://github.com/StarbreakersNet/miroar/issues) avec la version des deux côtés (Réglages > Général, sur le client et sur l'hôte), ce que vous avez fait, et les lignes copiées depuis la page Journaux (les deux onglets).

## Désinstaller Miroar

- **Client** : quittez Miroar et mettez `Miroar.app` à la corbeille. Ses réglages et ses hôtes appairés sont dans `~/Library/Application Support/Miroar`, ses journaux dans `~/Library/Logs/Miroar`.
- **Hôte** : dans Windows, Paramètres > Applications > **Applications installées** > Miroar > **Désinstaller**. Si l'hôte démarre avec Windows, Windows demande les droits administrateur : le service, sa règle de pare-feu et ses journaux partent aussi. Vos réglages et vos clients appairés sont gardés pour une prochaine installation, sauf si vous cochez **Supprimer les données de l'application**. L'autorisation réseau donnée dans la demande du pare-feu reste dans la liste du pare-feu Windows, sans effet.
- **Hôte sans l'installeur** (`miroar.exe` extrait du zip) : réglez **L'hôte répond à partir de** sur **À la main** dans **Réglages** > **Général** (cela retire aussi le service du démarrage avec Windows), choisissez **Quitter** dans le menu de l'icône, puis supprimez `miroar.exe` et son dossier. Ses réglages et ses clients appairés sont dans `%APPDATA%\Miroar`, ses journaux dans `%LOCALAPPDATA%\Miroar\logs` (et dans `%ProgramData%\Miroar\logs` après un démarrage avec Windows).
- Pour empêcher un client de regarder sans rien désinstaller : sur l'hôte, **Oubliez**-le sur la page État. Sur le client, **Retirer** enlève l'hôte de la liste.
