//! Remplacement du programme par celui de l'archive téléchargée.
//!
//! Un exécutable en cours d'exécution ne peut pas être effacé sous Windows, mais il peut être
//! renommé : l'ancien devient `….old`, effacé au démarrage suivant. Sous macOS, le paquet
//! `.app` entier est remplacé, au même endroit.

use std::path::{Path, PathBuf};

use crate::fetch;

/// Ce que l'archive de la Release contient pour ce programme, sur ce système.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Program {
    /// Un exécutable seul (le serveur Windows) : les fichiers à côté de lui, dont ses
    /// réglages, ne sont jamais touchés.
    Executable { asset: &'static str, name: &'static str },
    /// Une app macOS (`bundle` : `Miroar.app`).
    MacApp { asset: &'static str, bundle: &'static str },
    /// Aucune archive publiée pour ce système : la nouvelle version est seulement signalée.
    Manual,
}

impl Program {
    /// Les noms d'archives sont ceux de `.github/workflows/build.yml`.
    pub fn server() -> Self {
        if cfg!(windows) {
            Self::Executable { asset: "Miroar-Server-Windows.zip", name: "miroar-server" }
        } else {
            Self::Manual
        }
    }

    pub fn client() -> Self {
        if cfg!(target_os = "macos") {
            Self::MacApp { asset: "Miroar-macOS.zip", bundle: "Miroar.app" }
        } else {
            Self::Manual
        }
    }

    pub fn asset(self) -> Option<&'static str> {
        match self {
            Self::Executable { asset, .. } | Self::MacApp { asset, .. } => Some(asset),
            Self::Manual => None,
        }
    }

    /// Ce qui sera remplacé : l'exécutable, ou le paquet `.app` qui le contient.
    pub fn target(self) -> Option<PathBuf> {
        let exe = std::env::current_exe().ok()?;
        match self {
            Self::Executable { .. } => Some(exe),
            Self::MacApp { .. } => app_bundle(&exe),
            Self::Manual => None,
        }
    }
}

fn app_bundle(exe: &Path) -> Option<PathBuf> {
    exe.ancestors().find(|dir| dir.extension().is_some_and(|ext| ext == "app")).map(Path::to_path_buf)
}

/// Installe l'archive ; rend le chemin à relancer (l'exécutable ou le paquet `.app`).
pub fn install(program: Program, archive: &Path, work: &Path) -> Result<PathBuf, String> {
    let target = program.target().ok_or("programme introuvable")?;
    match program {
        Program::Executable { name, .. } => install_executable(name, archive, work, &target)?,
        Program::MacApp { bundle, .. } => install_app(bundle, archive, &target)?,
        Program::Manual => return Err("pas d'installation automatique sur ce système".into()),
    }
    Ok(target)
}

/// Lance la version installée ; le programme en cours doit quitter juste après.
pub fn relaunch(target: &Path, args: &[std::ffi::OsString]) -> std::io::Result<()> {
    if target.extension().is_some_and(|ext| ext == "app") {
        // `open` ne fait que ramener l'app au premier plan tant que l'ancienne tourne encore.
        let script = "sleep 1; /usr/bin/open \"$0\"";
        std::process::Command::new("/bin/sh").arg("-c").arg(script).arg(target).spawn().map(drop)
    } else {
        std::process::Command::new(target).args(args).spawn().map(drop)
    }
}

fn run(program: &Path, args: &[&std::ffi::OsStr]) -> Result<(), String> {
    let output =
        fetch::command(program).args(args).output().map_err(|error| format!("{} : {error}", program.display()))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!("{} : {}", program.display(), String::from_utf8_lossy(&output.stderr).trim()))
    }
}

fn install_executable(name: &str, archive: &Path, work: &Path, exe: &Path) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(work);
    std::fs::create_dir_all(work).map_err(|error| format!("{} : {error}", work.display()))?;
    run(&fetch::system_tool("tar"), &["-xf".as_ref(), archive.as_os_str(), "-C".as_ref(), work.as_os_str()])?;
    let file_name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let new = find_file(work, &file_name).ok_or_else(|| format!("archive inattendue ({file_name} absent)"))?;
    let result = replace_file(&new, exe);
    let _ = std::fs::remove_dir_all(work);
    result
}

/// Le fichier à la racine de `dir`, ou dans l'un de ses sous-dossiers directs.
fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    let direct = dir.join(name);
    if direct.is_file() {
        return Some(direct);
    }
    std::fs::read_dir(dir).ok()?.filter_map(|entry| entry.ok().map(|e| e.path().join(name))).find(|p| p.is_file())
}

/// Remplace `target` par `new` ; en cas d'échec, `target` revient tel quel.
fn replace_file(new: &Path, target: &Path) -> Result<(), String> {
    let old = old_path(target);
    let _ = std::fs::remove_file(&old);
    std::fs::rename(target, &old).map_err(|error| format!("{} : {error}", target.display()))?;
    if let Err(error) = std::fs::copy(new, target) {
        let _ = std::fs::remove_file(target);
        let _ = std::fs::rename(&old, target);
        return Err(format!("{} : {error}", target.display()));
    }
    Ok(())
}

pub fn old_path(target: &Path) -> PathBuf {
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(".old");
    target.with_file_name(name)
}

/// Le dossier de travail est à côté de l'app : les renommages restent sur le même disque.
fn install_app(bundle_name: &str, archive: &Path, bundle: &Path) -> Result<(), String> {
    let parent = bundle.parent().ok_or("dossier de l'app introuvable")?;
    let work = parent.join(format!(".miroar-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work)
        .map_err(|error| format!("écriture impossible dans {} ({error}) : droits insuffisants ?", parent.display()))?;
    let result = swap_app(bundle_name, archive, bundle, &work);
    let _ = std::fs::remove_dir_all(&work);
    result
}

fn swap_app(bundle_name: &str, archive: &Path, bundle: &Path, work: &Path) -> Result<(), String> {
    run(&fetch::system_tool("ditto"), &["-x".as_ref(), "-k".as_ref(), archive.as_os_str(), work.as_os_str()])?;
    let new = work.join(bundle_name);
    if !new.join("Contents/MacOS").is_dir() {
        return Err(format!("archive inattendue ({bundle_name} absente)"));
    }
    let old = work.join("old.app");
    std::fs::rename(bundle, &old).map_err(|error| format!("{} : {error}", bundle.display()))?;
    if let Err(error) = std::fs::rename(&new, bundle) {
        let _ = std::fs::rename(&old, bundle);
        return Err(format!("{} : {error}", bundle.display()));
    }
    // Téléchargée par curl, l'app n'a normalement pas d'attribut de quarantaine ; on s'en assure.
    let _ = run(&fetch::system_tool("xattr"), &["-dr".as_ref(), "com.apple.quarantine".as_ref(), bundle.as_os_str()]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("miroar-update-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn old_files_keep_their_name() {
        assert_eq!(old_path(Path::new("/opt/miroar/miroar-server")), PathBuf::from("/opt/miroar/miroar-server.old"));
        assert_eq!(
            old_path(Path::new("C:/Miroar/miroar-server.exe")),
            PathBuf::from("C:/Miroar/miroar-server.exe.old")
        );
    }

    #[test]
    fn bundle_is_found_above_the_executable() {
        let exe = Path::new("/Applications/Miroar.app/Contents/MacOS/miroar");
        assert_eq!(app_bundle(exe), Some(PathBuf::from("/Applications/Miroar.app")));
        assert_eq!(app_bundle(Path::new("/usr/local/bin/miroar")), None);
    }

    #[test]
    fn executable_is_found_at_root_or_in_a_folder() {
        let dir = temp_dir("find");
        std::fs::create_dir_all(dir.join("Miroar")).unwrap();
        std::fs::write(dir.join("Miroar").join("miroar-server.exe"), "2").unwrap();
        assert_eq!(find_file(&dir, "miroar-server.exe"), Some(dir.join("Miroar").join("miroar-server.exe")));
        std::fs::write(dir.join("miroar-server.exe"), "2").unwrap();
        assert_eq!(find_file(&dir, "miroar-server.exe"), Some(dir.join("miroar-server.exe")));
        assert_eq!(find_file(&dir, "absent.exe"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn file_is_replaced_with_a_way_back() {
        let dir = temp_dir("replace");
        let (new, target) = (dir.join("new"), dir.join("miroar-server.exe"));
        std::fs::write(&target, "1").unwrap();
        // Échec (nouveau fichier absent) : l'ancien revient.
        assert!(replace_file(&new, &target).is_err());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "1");
        std::fs::write(&new, "2").unwrap();
        replace_file(&new, &target).unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "2");
        assert_eq!(std::fs::read_to_string(old_path(&target)).unwrap(), "1");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
