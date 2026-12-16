# Identité visuelle

Miroar renvoie l'écran du PC sur le Mac, comme un miroir : le logo montre deux bandes, l'image du PC et son reflet plus pâle. L'interface reprend la charte de Baskul (polices système, rayons, panneaux, thème sombre si le système l'est) ; seul l'accent change, pour que chaque app des Starbreakers ait sa couleur.

## Logo

- Source : `app/app-icon.svg`, copiée dans `app/src/assets/logo.svg` pour la fenêtre.
- Carré arrondi de la couleur de l'accent en clair (`#0a72b0`), uni ; une bande blanche pleine (l'écran du PC) au-dessus d'une bande blanche translucide (son reflet).
- Ce sont les seules couleurs écrites hors du thème : si l'accent change, mettre à jour les deux SVG puis régénérer les icônes des systèmes (`app/src-tauri/icons/`) :

```bash
cd app && yarn tauri icon app-icon.svg
```

Puis garder seulement les fichiers listés dans `bundle.icon` de `tauri.conf.json` (et `icon.png`).

## Couleurs

Toutes les couleurs sont dans le thème Naive UI, `app/src/utils/naiveTheme.ts`, repris de Baskul. Chaque famille (`primary`, `info`, `success`, `warning`, `error`) y est déclarée par trois teintes : couleur, survol, appui ; l'accent, une seule fois par thème (`ACCENT_LIGHT`, `ACCENT_DARK`), sert à `primary` et à `info`.

| Rôle | Clair | Sombre |
|---|---|---|
| Accent (`primary`, `info`) : bleu ciel, teinte OKLCH 235° | `#0a72b0` | `#38bdf8` |
| Succès | `#16a34a` | `#4ade80` |
| Avertissement | `#d97706` | `#fbbf24` |
| Erreur | `#dc2626` | `#f87171` |

L'accent est choisi hors des couleurs d'état, comme le violet de Baskul (285°) : à 235°, il est à plus de 80° du succès (150°, aussi le vert de Metrx) et loin de l'erreur et de l'avertissement. Contraste : 5,2 avec le texte blanc des boutons en clair, 8 sur les cartes en sombre.
