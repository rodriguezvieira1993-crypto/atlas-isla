//! LAS VERSIONES NUEVAS DEL D21 LAUNCHER. Ya no se instalan a escondidas: el launcher avisa
//! («Hay una versión nueva · Actualizar ahora»). Si alguien la ignora 3 días, se instala sola al
//! arrancar, para que el equipo no se quede con versiones viejas (decisión de Alejandro, 2026-12-01).
//! Solo se aceptan versiones firmadas con la llave de D21 (la pública va en tauri.conf.json).

use crate::solo_local;
use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, Window};
use tauri_plugin_updater::UpdaterExt;

const DIAS_DE_GRACIA: u64 = 3;

#[derive(Clone, Serialize, Default)]
pub struct Version {
    pub version: String,
    pub notas: Option<String>,
}

/// La versión nueva conocida (si hay).
#[derive(Default)]
pub struct Pendiente(pub Mutex<Option<Version>>);

fn archivo(app: &AppHandle) -> Option<std::path::PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("version-vista.txt"))
}

fn ahora() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Cada cuánto se vuelve a preguntar si hay versión nueva (el launcher suele quedar abierto todo
/// el día, así que revisar solo al arrancar no alcanzaba · pedido de Alejandro, 2026-12-02).
const REVISAR_CADA: std::time::Duration = std::time::Duration::from_secs(60 * 60);

/// Al arrancar y luego cada hora: ¿hay versión nueva? Se avisa en el launcher y se anota desde
/// cuándo se conoce. La instalación sola (pasados los días de gracia) solo ocurre al arrancar,
/// nunca a mitad del trabajo.
pub fn revisar_al_arrancar(app: AppHandle) {
    std::thread::spawn(move || {
        let mut al_arrancar = true;
        loop {
            tauri::async_runtime::block_on(revisar(&app, al_arrancar));
            al_arrancar = false;
            std::thread::sleep(REVISAR_CADA);
        }
    });
}

async fn revisar(app: &AppHandle, al_arrancar: bool) {
    let Ok(u) = app.updater() else { return };
    let Ok(Some(update)) = u.check().await else { return };
    let v = Version { version: update.version.clone(), notas: update.body.clone() };
    *app.state::<Pendiente>().0.lock().unwrap() = Some(v.clone());
    let _ = app.emit("version_nueva", v.clone());

    let Some(f) = archivo(app) else { return };
    let visto = std::fs::read_to_string(&f).unwrap_or_default();
    let desde = visto
        .split_once(' ')
        .filter(|(ver, _)| *ver == v.version)
        .and_then(|(_, t)| t.trim().parse::<u64>().ok());
    match desde {
        Some(t) if al_arrancar && ahora().saturating_sub(t) > DIAS_DE_GRACIA * 86_400 => {
            if update.download_and_install(|_, _| {}, || {}).await.is_ok() {
                app.restart();
            }
        }
        Some(_) => {}
        None => {
            if let Some(d) = f.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(&f, format!("{} {}", v.version, ahora()));
        }
    }
}

#[tauri::command]
pub fn estado_version(app: AppHandle, window: Window) -> Result<serde_json::Value, String> {
    solo_local(&window)?;
    let actual = app.package_info().version.to_string();
    let nueva = app.state::<Pendiente>().0.lock().map_err(|_| "error interno")?.clone();
    Ok(serde_json::json!({ "actual": actual, "nueva": nueva }))
}

/// «Actualizar ahora»: baja, instala y reinicia. Avisa el avance con el evento `progreso_version`.
#[tauri::command]
pub async fn instalar_version(app: AppHandle, window: Window) -> Result<(), String> {
    solo_local(&window)?;
    let u = app.updater().map_err(|e| e.to_string())?;
    let update = u
        .check()
        .await
        .map_err(|_| "Sin conexión para buscar la versión nueva.".to_string())?
        .ok_or("Ya tienes la última versión.")?;
    let h = app.clone();
    let mut bajado: u64 = 0;
    update
        .download_and_install(
            move |trozo, total| {
                bajado += trozo as u64;
                let _ = h.emit("progreso_version", (bajado, total));
            },
            || {},
        )
        .await
        .map_err(|e| format!("No se pudo instalar: {e}"))?;
    app.restart();
}
