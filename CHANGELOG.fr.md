# Journal des modifications

La traduction française de [`CHANGELOG.md`](CHANGELOG.md), à partir de la version qui suit la 0.10.8. Les versions plus anciennes sont en anglais seulement.

## [Unreleased]

### Changements

- Sous macOS, les statistiques masquées ne prennent plus de temps au processeur : leur panneau n'est mis en page que lorsqu'il s'affiche

## [0.13.0] - 2026-12-27

### Nouveautés

- Un installeur pour Windows, `Miroar-Windows-Setup.exe` : Miroar va dans le bon dossier et dans le menu Démarrer, sans droits administrateur, et se retire depuis les applications installées, service du démarrage avec Windows compris. Les réglages et les clients appairés sont gardés, sauf demande contraire. Un Miroar déjà utilisé n'a rien à faire
- Une image disque pour macOS, `Miroar-macOS.dmg` : glissez Miroar sur Applications

### Changements

- Le titre "Bientôt retiré" des notes de version devient "Déprécié"

### Corrections

- Désactiver le démarrage de l'hôte avec Windows retire aussi sa règle du pare-feu Windows

## [0.12.0] - 2026-12-23

### Nouveautés

- Les journaux du client suivent la latence du flux : une ligne par minute donne le temps de chaque étape, de l'écran de l'hôte à celui du client, en moyenne et pour la pire seconde

### Changements

- Les notes de la version installée sont celles de sa page GitHub, gardées pour être lues hors ligne : une correction faite sur cette page apparaît aussi dans l'app

### Retiré

- "Affichage des images (expérimental)", dans le menu "…" de la fenêtre du flux : les images sont de nouveau toujours synchronisées avec l'écran. Partir au plus tôt ne faisait rien gagner en jeu, et des images ne s'affichaient jamais

### Corrections

- Sous macOS 26, survoler les boutons rouge, jaune et vert de la barre du flux affiche leurs trois symboles à la fois

## [0.11.0] - 2026-12-23

### Nouveautés

- Canal de mise à jour, dans les réglages généraux du client et de l'hôte : stable, beta (les nouveautés en avance) ou alpha (des essais)
- "Revenir à la … maintenant", après avoir quitté le canal beta ou alpha : la dernière version du canal choisi s'installe tout de suite, réglages et appairages gardés
- "Mettre à jour l'hôte" et "Tout mettre à jour" font aussi passer l'hôte sur le canal du client quand celui-ci a une version que l'hôte ne peut pas recevoir autrement
- Les notes de version suivent la langue de l'app : elles sont maintenant aussi écrites en français, les plus anciennes restent en anglais

### Changements

- Quand le client et l'hôte ne se comprennent pas, le message dit lequel des deux est trop ancien

### Corrections

- Les appairages et les réglages ne sont plus perdus quand leur fichier est illisible, par exemple après un retour à une version plus ancienne : le fichier est gardé à côté au lieu d'être remplacé, et le client garde ses hôtes et ses appairages même si ses réglages sont illisibles
- L'hôte ignore un réglage qu'il ne connaît pas, au lieu de reprendre ses réglages par défaut
