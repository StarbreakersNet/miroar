# Identité visuelle

Logo : **« Écran ouvert »**. Un soleil se lève dans un écran sans bord bas : l'horizon remplace le bord, et le reflet rayé passe dessous, comme l'image de l'hôte renvoyée sur le client. L'interface reprend la charte de Baskul (polices système, panneaux, thème sombre si le système l'est) ; seule la palette change, pour que chaque app des Starbreakers ait sa couleur.

## Fichiers

| Fichier | Usage |
|---|---|
| `brand/logo/miroar-mark.svg` | Marque en couleur, à partir de 48 px environ |
| `brand/logo/miroar-mark-small.svg` | Marque simplifiée pour 16 à 32 px ; copiée dans `app/src/assets/logo.svg` pour la barre latérale |
| `brand/logo/*-mono.svg`, `miroar-wordmark.svg` | Monochrome en `currentColor` |
| `brand/logo/miroar-logo-dark-bg.svg`, `miroar-logo-light-bg.svg` | Marque et nom (Space Grotesk SemiBold vectorisée, rien à embarquer) |
| `brand/logo/reserve/miroar-mark-1a.svg` | Piste « Miroir d'eau », gardée en réserve |
| `brand/app-icon.svg`, `app-icon-small.svg` | Sources de l'icône (gabarit macOS 1024 px ; la petite pour 48 px et moins) |
| `app/src-tauri/icons/` | Icônes de l'app, dont `tray/trayTemplate*.png` pour la barre des menus macOS |
| `app/src/utils/naiveTheme.ts` | Thème Naive UI |
| `app/src/assets/tokens.css` | Les mêmes couleurs en variables `--mr-*`, pour ce que Naive UI ne dessine pas |
| `brand/tools/` | Générateur des logos et icônes |

Ne pas lancer `yarn tauri icon` : il regénère tout depuis une seule image et perdrait la marque simplifiée des petites tailles. Pour modifier le logo, changer `brand/tools/marks.py` puis :

```bash
pip install cairosvg fonttools pillow
python3 brand/tools/build.py SpaceGrotesk-SemiBold.ttf /tmp/miroar-brand
```

et recopier les fichiers produits aux emplacements ci-dessus.

## Palette « Aube »

Teintes OKLCH 323 à 346°, à 38° du violet de Baskul (285°) et loin du vert de Metrx (153°). Info en cyan (212°). Succès, avertissement et erreur sont ceux de StarbreakersNet.

| Rôle | Sombre | Clair |
|---|---|---|
| Fond | `#110b0e` | `#faf5f8` |
| Surface | `#1a1417` | `#ffffff` |
| Bordure | `#352e32` | `#e3dbdf` |
| Texte | `#f3ecf0` | `#22171d` |
| Texte secondaire | `#b2a7ad` | `#5e5158` |
| Primaire | `#f9a8d4`, texte sombre dessus | `#9a19a9`, texte blanc dessus |
| Survol / appui | `#ffc5e3` / `#de8fba` | `#b02dc0` / `#851293` |
| Info | `#22d3ee` | `#00768a` |
| Dégradé de marque | `#f9a8d4` → `#c026d3` | idem |

Contrastes : texte principal 16,8:1 en sombre, primaire sombre 10:1 avec son texte, primaire clair 6,8:1 avec le texte blanc.
