# Journal des modifications

La traduction française de [`CHANGELOG.md`](CHANGELOG.md), à partir de la version qui suit la 0.10.8. Les versions plus anciennes sont en anglais seulement.

## [Unreleased]

### Nouveautés

- Les notes de version suivent la langue de l'app : elles sont maintenant aussi écrites en français, les plus anciennes restent en anglais

### Corrections

- Les appairages et les réglages ne sont plus perdus quand leur fichier est illisible, par exemple après un retour à une version plus ancienne : le fichier est gardé à côté au lieu d'être remplacé, et le client garde ses hôtes et ses appairages même si ses réglages sont illisibles
- L'hôte ignore un réglage qu'il ne connaît pas, au lieu de reprendre ses réglages par défaut
