//! LOS PROGRAMAS D21: nuestras copias de los programas de storytold con el menú y el panel de ATLAS.
//! Cada uno vive en su repo (d21-lienzo, d21-montaje, …), que se compila y publica solo los domingos.
//!
//! El launcher los instala y los actualiza: baja el manifiesto (`lienzo.json`, `montaje.json`, …) de
//! la última release, baja el zip, comprueba el tamaño, el sha256 y la firma de D21 (la misma llave
//! que firma el launcher) y lo descomprime en `%LOCALAPPDATA%\D21\<Carpeta>`. Las preferencias de
//! cada programa viven en su carpeta de datos (modo portable) y nunca se tocan al actualizar.

use crate::solo_local;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{Emitter, Window};

/// Llave pública de D21: la misma de `tauri.conf.json` → `plugins.updater.pubkey`.
const LLAVE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDUwMzVCREZENzU3QTZERTUKUldUbGJYcDEvYjAxVUxocTh0ejNmSjFFczlkNU4wMzNoMWIzZHFvZ042MHA3ZzArcVFOMmlybXUK";
/// Un programa D21. `id` es el mismo que usa ATLAS en «Programas del launcher».
#[derive(Clone, Copy)]
pub struct App {
    pub id: &'static str,
    pub nombre: &'static str,
    /// Carpeta en `%LOCALAPPDATA%\D21`.
    pub carpeta: &'static str,
    /// Repo de GitHub y manifiesto de su release.
    repo: &'static str,
    manifiesto: &'static str,
    pub exe: &'static str,
    pub cli: &'static str,
    /// Lo que trae el zip y nunca se borra al actualizar: los datos de la persona.
    pub datos: &'static str,
}

/// Los programas D21 publicados o en preparación. Uno nuevo se suma aquí.
pub const APPS: &[App] = &[
    App { id: "lienzo", nombre: "D21 Lienzo", carpeta: "Lienzo", repo: "d21-lienzo", manifiesto: "lienzo.json", exe: "photocraft.exe", cli: "photocraft-cli.exe", datos: "PhotoCraftData" },
    App { id: "filmcraft", nombre: "D21 Montaje", carpeta: "Montaje", repo: "d21-montaje", manifiesto: "montaje.json", exe: "filmcraft.exe", cli: "filmcraft-cli.exe", datos: "FilmCraftData" },
];

pub fn app(id: &str) -> Result<App, String> {
    APPS.iter().copied().find(|a| a.id == id).ok_or_else(|| format!("No conozco el programa «{id}»."))
}

pub fn lienzo() -> App {
    APPS[0]
}

/// `%LOCALAPPDATA%\D21\<Carpeta>` de un programa D21.
pub fn carpeta_de(a: &App) -> Option<PathBuf> {
    std::env::var("LOCALAPPDATA").ok().map(|l| Path::new(&l).join("D21").join(a.carpeta))
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Manifiesto {
    version: String,
    etiqueta: String,
    fecha: String,
    #[serde(skip_serializing)]
    url: String,
    tamano: u64,
    #[serde(skip_serializing)]
    sha256: String,
    #[serde(default, skip_serializing)]
    firma: String,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Instalado {
    version: String,
    etiqueta: String,
    fecha: String,
}

#[derive(Serialize)]
pub struct Estado {
    instalado: Option<Instalado>,
    /// La release publicada, solo si es distinta de la instalada.
    nueva: Option<Manifiesto>,
}

fn carpeta(a: &App) -> Result<PathBuf, String> {
    carpeta_de(a).ok_or_else(|| "No encontré la carpeta de programas.".to_string())
}

fn leer_instalado(a: &App, dir: &Path) -> Option<Instalado> {
    if !dir.join(a.exe).is_file() {
        return None;
    }
    serde_json::from_slice(&std::fs::read(dir.join("instalado.json")).ok()?).ok()
}

fn cliente(espera: u64) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(espera))
        .user_agent(concat!("D21-Launcher/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())
}

async fn manifiesto(a: &App) -> Result<Manifiesto, String> {
    let url = format!("https://github.com/rodriguezvieira1993-crypto/{}/releases/latest/download/{}", a.repo, a.manifiesto);
    cliente(15)?
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|_| format!("No pude revisar la versión publicada de {}.", a.nombre))?
        .json()
        .await
        .map_err(|_| format!("La versión publicada de {} vino incompleta.", a.nombre))
}

#[tauri::command]
pub async fn d21_estado(window: Window, id: String) -> Result<Estado, String> {
    solo_local(&window)?;
    estado(&app(&id)?).await
}

#[tauri::command]
pub async fn lienzo_estado(window: Window) -> Result<Estado, String> {
    solo_local(&window)?;
    estado(&lienzo()).await
}

async fn estado(a: &App) -> Result<Estado, String> {
    let instalado = leer_instalado(a, &carpeta(a)?);
    // Sin internet se sigue mostrando lo instalado; solo no hay aviso de versión nueva.
    let nueva = manifiesto(a).await.ok().filter(|m| instalado.as_ref().map_or(true, |i| i.etiqueta != m.etiqueta));
    Ok(Estado { instalado, nueva })
}

/// Llave y firma minisign en el formato del updater de Tauri (base64 del texto de cada una).
fn llave_y_firma(firma_b64: &str) -> Option<(minisign_verify::PublicKey, minisign_verify::Signature)> {
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD;
    let llave = String::from_utf8(b64.decode(LLAVE).ok()?).ok()?;
    let firma = String::from_utf8(b64.decode(firma_b64.trim()).ok()?).ok()?;
    Some((minisign_verify::PublicKey::decode(&llave).ok()?, minisign_verify::Signature::decode(&firma).ok()?))
}

/// Un .exe abierto en Windows no se deja abrir para escritura: así sabemos si el programa está abierto.
fn en_uso(exe: &Path) -> bool {
    exe.is_file() && std::fs::OpenOptions::new().write(true).open(exe).is_err()
}

/// Descomprime en `.nuevo` (directo al disco, sin cargar el programa en memoria) y luego reemplaza
/// los archivos uno por uno, sin tocar su carpeta de datos ni nada que el zip no traiga.
fn descomprimir(a: &App, zip: &Path, dir: &Path) -> Result<(), String> {
    let nuevo = dir.join(".nuevo");
    let _ = std::fs::remove_dir_all(&nuevo);
    std::fs::create_dir_all(&nuevo).map_err(|e| e.to_string())?;
    let f = std::fs::File::open(zip).map_err(|e| e.to_string())?;
    let mut archivo = zip::ZipArchive::new(std::io::BufReader::new(f)).map_err(|_| "El zip vino dañado.")?;
    let mut nombres = Vec::new();
    for i in 0..archivo.len() {
        let mut e = archivo.by_index(i).map_err(|e| e.to_string())?;
        if e.is_dir() {
            continue;
        }
        // Solo archivos sueltos en la raíz, sin rutas raras.
        let Some(nombre) = e.enclosed_name().and_then(|p| p.file_name().map(|n| n.to_owned())) else { continue };
        if nombre.to_string_lossy().eq_ignore_ascii_case(a.datos) {
            continue;
        }
        let mut salida = std::fs::File::create(nuevo.join(&nombre)).map_err(|e| e.to_string())?;
        std::io::copy(&mut e, &mut salida).map_err(|_| format!("No pude descomprimir {} (¿hay espacio en el disco?).", a.nombre))?;
        nombres.push(nombre);
    }
    if !nuevo.join(a.exe).is_file() {
        let _ = std::fs::remove_dir_all(&nuevo);
        return Err("Al zip le falta el programa.".into());
    }
    for n in &nombres {
        let destino = dir.join(n);
        let _ = std::fs::remove_file(&destino);
        std::fs::rename(nuevo.join(n), &destino).map_err(|e| format!("No pude poner {}: {e}", n.to_string_lossy()))?;
    }
    let _ = std::fs::remove_dir_all(&nuevo);
    Ok(())
}

#[tauri::command]
pub async fn d21_instalar(window: Window, id: String) -> Result<Instalado, String> {
    solo_local(&window)?;
    instalar(&window, app(&id)?).await
}

#[tauri::command]
pub async fn lienzo_instalar(window: Window) -> Result<Instalado, String> {
    solo_local(&window)?;
    instalar(&window, lienzo()).await
}

async fn instalar(window: &Window, a: App) -> Result<Instalado, String> {
    let dir = carpeta(&a)?;
    if en_uso(&dir.join(a.exe)) {
        return Err(format!("Cierra {} para actualizarlo.", a.nombre));
    }
    let m = manifiesto(&a).await?;
    if m.firma.trim().is_empty() {
        return Err("La versión publicada no trae la firma de D21; no la instalo.".into());
    }

    let (pk, sig) = llave_y_firma(&m.firma).ok_or("La firma de D21 vino dañada; no la instalo.")?;
    let mut verificador = pk.verify_stream(&sig).map_err(|_| "La firma de D21 no es del tipo esperado; no la instalo.")?;

    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let descarga = dir.join(".descarga.zip");
    let mut r = cliente(1800)?
        .get(&m.url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|_| format!("No pude bajar {}.", a.nombre))?;
    let total = r.content_length().unwrap_or(m.tamano);
    let mut archivo = std::fs::File::create(&descarga).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let (mut bajado, mut ultimo) = (0u64, 0u64);
    while let Some(c) = r.chunk().await.map_err(|_| format!("Se cortó la descarga de {}.", a.nombre))? {
        archivo.write_all(&c).map_err(|_| "No pude guardar la descarga (¿hay espacio en el disco?).".to_string())?;
        hash.update(&c);
        verificador.update(&c);
        bajado += c.len() as u64;
        if bajado - ultimo > 1024 * 1024 || bajado == total {
            ultimo = bajado;
            let _ = window.emit("d21_progreso", (a.id, bajado, total));
            if a.id == "lienzo" {
                let _ = window.emit("lienzo_progreso", (bajado, total));
            }
        }
    }
    drop(archivo);

    let limpiar = |msg: &str| {
        let _ = std::fs::remove_file(&descarga);
        msg.to_string()
    };
    if bajado != m.tamano || format!("{:x}", hash.finalize()) != m.sha256.to_lowercase() {
        return Err(limpiar("La descarga no coincide con la publicada; no la instalo."));
    }
    if verificador.finalize().is_err() {
        return Err(limpiar("La firma de D21 no coincide; no la instalo."));
    }

    let (d, z) = (dir.clone(), descarga.clone());
    let hecho = tauri::async_runtime::spawn_blocking(move || descomprimir(&a, &z, &d)).await.map_err(|e| e.to_string());
    let _ = std::fs::remove_file(&descarga);
    hecho??;

    let inst = Instalado { version: m.version, etiqueta: m.etiqueta, fecha: m.fecha };
    std::fs::write(dir.join("instalado.json"), serde_json::to_vec_pretty(&inst).unwrap_or_default()).map_err(|e| e.to_string())?;
    Ok(inst)
}

#[tauri::command]
pub fn d21_abrir(window: Window, id: String) -> Result<(), String> {
    solo_local(&window)?;
    abrir(&app(&id)?)
}

#[tauri::command]
pub fn lienzo_abrir(window: Window) -> Result<(), String> {
    solo_local(&window)?;
    abrir(&lienzo())
}

fn abrir(a: &App) -> Result<(), String> {
    let dir = carpeta(a)?;
    let exe = dir.join(a.exe);
    if !exe.is_file() {
        return Err(format!("{} no está instalado.", a.nombre));
    }
    std::process::Command::new(&exe).current_dir(&dir).spawn().map(|_| ()).map_err(|e| format!("No se pudo abrir: {e}"))
}
