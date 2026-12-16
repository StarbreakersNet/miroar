//! Affichage du flux dans une fenêtre native (étape 2 : `CAMetalLayer`), hors de la WebView.

use serde::{Deserialize, Serialize};

/// Présentation de la fenêtre du flux. `Borderless` sert à poser un flux ultra-large
/// (3840 × 1080) sur une partie de l'écran sans barre de titre : seul le flux est visible.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WindowMode {
    #[default]
    Windowed,
    Borderless,
    Fullscreen,
}
