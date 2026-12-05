//! LOS PROGRAMAS DE DISEÑO (los de Laura, familia ArtCraft) que el launcher abre o ayuda a instalar.
//!
//! No los instalamos nosotros: si no están en la computadora, el launcher abre su página oficial de
//! descargas. Si están, se buscan en las carpetas donde se instalan (`%USERPROFILE%\Apps\…` para los
//! portables y `%LOCALAPPDATA%\Programs\ArtCraft\…` para los del ArtCraft Launcher).

use crate::solo_local;
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Window};
use tauri_plugin_opener::OpenerExt;

/// (nombre visible, ejecutable, repositorio oficial)
/// PhotoCraft no va: lo reemplaza el D21 Lienzo, nuestra copia (ver `lienzo.rs`; decisión 2026-12-04).
const PROGRAMAS: [(&str, &str, &str); 5] = [
    ("VectorCraft", "vectorcraft.exe", "vectorcraft"),
    ("LightCraft", "lightcraft.exe", "lightcraft"),
    ("FilmCraft", "filmcraft.exe", "filmcraft"),
    ("EffectCraft", "effectcraft.exe", "effectcraft"),
    ("FigCraft", "figcraft.exe", "figcraft"),
];

#[derive(Serialize)]
pub struct Programa {
    nombre: &'static str,
    instalado: bool,
    version: Option<String>,
}

fn raices() -> Vec<PathBuf> {
    let mut r = Vec::new();
    if let Ok(u) = std::env::var("USERPROFILE") {
        r.push(Path::new(&u).join("Apps"));
    }
    if let Ok(l) = std::env::var("LOCALAPPDATA") {
        r.push(Path::new(&l).join("Programs").join("ArtCraft"));
    }
    r
}

/// Busca el ejecutable hasta 4 carpetas de profundidad (los zips traen una carpeta dentro de otra).
fn buscar(dir: &Path, exe: &str, nivel: u8) -> Option<PathBuf> {
    if nivel > 4 {
        return None;
    }
    let entradas = std::fs::read_dir(dir).ok()?;
    let mut sub = Vec::new();
    for e in entradas.flatten() {
        let p = e.path();
        if p.is_file() && p.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(exe)) {
            return Some(p);
        }
        if p.is_dir() {
            sub.push(p);
        }
    }
    sub.into_iter().find_map(|d| buscar(&d, exe, nivel + 1))
}

fn ubicar(exe: &str) -> Option<PathBuf> {
    raices().iter().find_map(|r| buscar(r, exe, 0))
}

/// La versión sale del nombre de la carpeta (`VectorCraft-0.9.1`), si lo trae.
fn version_de(p: &Path) -> Option<String> {
    p.ancestors().find_map(|a| {
        let n = a.file_name()?.to_string_lossy().to_string();
        let v = n.rsplit('-').next()?;
        (v.chars().next()?.is_ascii_digit() && v.contains('.')).then(|| v.to_string())
    })
}

#[tauri::command]
pub fn programas(window: Window) -> Result<Vec<Programa>, String> {
    solo_local(&window)?;
    Ok(PROGRAMAS
        .iter()
        .map(|(nombre, exe, _)| {
            let p = ubicar(exe);
            Programa { nombre, instalado: p.is_some(), version: p.as_deref().and_then(version_de) }
        })
        .collect())
}

#[tauri::command]
pub fn abrir_programa(window: Window, nombre: String) -> Result<(), String> {
    solo_local(&window)?;
    let (_, exe, _) = PROGRAMAS.iter().find(|(n, _, _)| *n == nombre).ok_or("Programa desconocido.")?;
    let p = ubicar(exe).ok_or("No está instalado en esta computadora.")?;
    std::process::Command::new(&p)
        .current_dir(p.parent().unwrap_or(Path::new(".")))
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("No se pudo abrir: {e}"))
}

/// Abre su página oficial de descargas en el navegador (no se baja nada de otro sitio).
#[tauri::command]
pub fn instalar_programa(app: AppHandle, window: Window, nombre: String) -> Result<(), String> {
    solo_local(&window)?;
    let (_, _, repo) = PROGRAMAS.iter().find(|(n, _, _)| *n == nombre).ok_or("Programa desconocido.")?;
    app.opener()
        .open_url(format!("https://github.com/storytold/{repo}/releases/latest"), None::<&str>)
        .map_err(|e| e.to_string())
}
