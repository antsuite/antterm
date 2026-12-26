//! Rama actual leyendo los archivos de Git, sin ejecutar `git`.
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Dónde está una carpeta dentro de Git.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// Carpeta del repositorio; desde un worktree, la del principal.
    pub root: String,
    /// Rama, o los 7 primeros caracteres del hash con HEAD separado.
    pub branch: Option<String>,
}
/// La rama de la carpeta. Toca el disco.
pub fn current(dir: &Path) -> Option<String> {
    place(dir)?.branch
}
/// Toca el disco.
pub fn place(dir: &Path) -> Option<Place> {
    // Como git, se sube por la ruta real y no por la de un enlace simbólico.
    let dir = dir.canonicalize().ok()?;
    let at = |root: &Path, head: &str| Some(Place { root: root.to_string_lossy().into(), branch: name(head) });
    for d in dir.ancestors() {
        let git = d.join(".git");
        if git.is_dir() {
            // Una carpeta `.git` sin HEAD no es un repositorio: se sigue subiendo.
            if let Some(head) = read(&git.join("HEAD")) {
                return at(d, &head);
            }
        } else if let Some(link) = read(&git) {
            // Worktree o submódulo; solo el primero tiene `commondir`.
            let target: PathBuf = d.join(link.strip_prefix("gitdir:")?.trim());
            let head = read(&target.join("HEAD"))?;
            let main = read(&target.join("commondir")).and_then(|c| target.join(c.trim()).canonicalize().ok());
            return match &main {
                Some(m) if m.file_name().is_some_and(|n| n == ".git") => at(m.parent()?, &head),
                // Repositorio sin carpeta de trabajo.
                Some(m) => at(m, &head),
                None => at(d, &head),
            };
        }
    }
    None
}
fn name(head: &str) -> Option<String> {
    let head = head.trim();
    if let Some(r) = head.strip_prefix("ref:") {
        let r = r.trim();
        // Con el formato reftable, HEAD contiene siempre `.invalid`.
        return Some(r.strip_prefix("refs/heads/").unwrap_or(r)).filter(|r| !r.is_empty() && *r != ".invalid").map(String::from);
    }
    (head.len() >= 40 && head.bytes().all(|b| b.is_ascii_hexdigit())).then(|| head[..7].into())
}
/// Solo archivos normales, porque abrir una tubería podría bloquear, y sin leer más de lo que ocupa una ruta.
fn read(p: &Path) -> Option<String> {
    if !p.metadata().ok()?.is_file() {
        return None;
    }
    let mut s = String::new();
    File::open(p).ok()?.take(8192).read_to_string(&mut s).ok()?;
    Some(s)
}
