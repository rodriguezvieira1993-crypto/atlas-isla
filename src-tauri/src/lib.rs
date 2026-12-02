//! ATLAS PARA WINDOWS (paso 3 de `docs/plan-isla-escritorio.md` en ATLAS).
//!
//! Un solo programa con:
//! - la ventana `main`: ATLAS de siempre (la web del servidor), con su ícono en el menú Inicio;
//! - la ventana `isla`: la isla D, transparente y siempre encima, arriba en el centro;
//! - el ícono junto al reloj: abrir ATLAS, silenciar, desconectar, salir.
//!
//! Arranca con Windows (sin abrir ATLAS, solo la isla), no se abre dos veces y se actualiza solo.

mod api;
mod clave;
mod pantalla;

use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, Url, Window, WindowEvent,
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_updater::UpdaterExt;

/// La dirección de ATLAS. Todo lo que el programa abre o pide va aquí.
pub const BASE: &str = "https://atlas-app.7iw1lw.easypanel.host";

/// Los comandos son solo para la isla (página local). La ventana de ATLAS es una web y no puede
/// usarlos aunque lo intentara.
pub(crate) fn solo_isla(window: &Window) -> Result<(), String> {
    if window.label() == "isla" {
        Ok(())
    } else {
        Err("No permitido.".into())
    }
}

/// Muestra la ventana de ATLAS, en la ruta pedida si viene (`/agenda?tarjeta=…`).
fn mostrar_atlas(app: &AppHandle, ruta: Option<&str>) {
    let Some(w) = app.get_webview_window("main") else { return };
    if let Some(r) = ruta.filter(|r| r.starts_with('/') && !r.starts_with("//")) {
        if let Ok(url) = Url::parse(&format!("{BASE}{r}")) {
            let _ = w.navigate(url);
        }
    }
    let _ = w.unminimize();
    let _ = w.show();
    let _ = w.set_focus();
}

#[tauri::command]
fn abrir_atlas(app: AppHandle, window: Window, ruta: Option<String>) -> Result<(), String> {
    solo_isla(&window)?;
    mostrar_atlas(&app, ruta.as_deref());
    Ok(())
}

/// La isla cambia de tamaño con su contenido (reposo, aviso, panel abierto) y se queda centrada
/// arriba del monitor principal. Fuera de ese tamaño no tapa nada.
#[tauri::command]
fn ajustar_isla(window: Window, ancho: f64, alto: f64) -> Result<(), String> {
    solo_isla(&window)?;
    let ancho = ancho.clamp(120.0, 900.0);
    let alto = alto.clamp(40.0, 760.0);
    window
        .set_size(LogicalSize::new(ancho, alto))
        .map_err(|e| e.to_string())?;
    if let Ok(Some(m)) = window.primary_monitor() {
        let escala = m.scale_factor();
        let x = m.position().x + ((m.size().width as f64 - ancho * escala) / 2.0).round() as i32;
        let y = m.position().y + (6.0 * escala).round() as i32;
        let _ = window.set_position(PhysicalPosition::new(x, y));
    }
    Ok(())
}

#[tauri::command]
fn mostrar_isla(window: Window) -> Result<(), String> {
    solo_isla(&window)?;
    window.show().map_err(|e| e.to_string())
}

fn menu_bandeja(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let abrir = MenuItem::with_id(app, "abrir", "Abrir ATLAS", true, None::<&str>)?;
    let hora = MenuItem::with_id(app, "silenciar_hora", "Silenciar 1 hora", true, None::<&str>)?;
    let manana = MenuItem::with_id(app, "silenciar_manana", "Silenciar hasta mañana", true, None::<&str>)?;
    let volver = MenuItem::with_id(app, "quitar_silencio", "Quitar el silencio", true, None::<&str>)?;
    let desconectar = MenuItem::with_id(app, "desconectar", "Desconectar esta computadora", true, None::<&str>)?;
    let salir = MenuItem::with_id(app, "salir", "Salir", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    Menu::with_items(app, &[&abrir, &sep, &hora, &manana, &volver, &sep2, &desconectar, &salir])
}

/// Busca y aplica una versión nueva sin preguntar (se instala en modo pasivo y reinicia).
fn buscar_actualizacion(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let Ok(updater) = app.updater() else { return };
        if let Ok(Some(update)) = updater.check().await {
            if update.download_and_install(|_, _| {}, || {}).await.is_ok() {
                app.restart();
            }
        }
    });
}

pub fn run() {
    tauri::Builder::default()
        // Primero: si ya está abierto, abrir otra vez solo trae la ventana de ATLAS.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            mostrar_atlas(app, None);
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--autostart"]),
        ))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(api::Conexion::default())
        .invoke_handler(tauri::generate_handler![
            api::estado_conexion,
            api::pedir_codigo,
            api::revisar_codigo,
            api::api_get,
            api::api_post,
            api::desconectar,
            abrir_atlas,
            ajustar_isla,
            mostrar_isla,
        ])
        .setup(|app| {
            let handle = app.handle().clone();

            // Arranca con Windows desde la primera vez que se abre.
            let _ = app.autolaunch().enable();

            // Abierto a mano: se ve ATLAS. Al arrancar Windows: solo la isla.
            let al_iniciar_windows = std::env::args().any(|a| a == "--autostart");
            if !al_iniciar_windows {
                mostrar_atlas(&handle, None);
            }

            let mut bandeja = TrayIconBuilder::with_id("atlas")
                .tooltip("ATLAS")
                .menu(&menu_bandeja(&handle)?)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id().as_ref() {
                    "abrir" => mostrar_atlas(app, None),
                    "silenciar_hora" => {
                        let _ = app.emit_to("isla", "silenciar", "hora");
                    }
                    "silenciar_manana" => {
                        let _ = app.emit_to("isla", "silenciar", "manana");
                    }
                    "quitar_silencio" => {
                        let _ = app.emit_to("isla", "silenciar", "nada");
                    }
                    "desconectar" => {
                        clave::borrar();
                        let _ = app.emit_to("isla", "desconectada", ());
                    }
                    "salir" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, e| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = e
                    {
                        mostrar_atlas(tray.app_handle(), None);
                    }
                });
            if let Some(icono) = app.default_window_icon() {
                bandeja = bandeja.icon(icono.clone());
            }
            bandeja.build(app)?;

            pantalla::vigilar(handle.clone());
            buscar_actualizacion(handle);
            Ok(())
        })
        .on_window_event(|window, event| {
            // Cerrar la ventana de ATLAS la esconde: el programa sigue con la isla y la bandeja.
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("no se pudo arrancar ATLAS para Windows");
}
