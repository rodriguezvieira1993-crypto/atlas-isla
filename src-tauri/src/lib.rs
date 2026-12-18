//! D21 LAUNCHER (antes «ATLAS para Windows»; plan en `docs/plan-isla-escritorio.md` de ATLAS).
//!
//! Un solo programa con:
//! - `launcher`: el inicio: ATLAS (con la isla y el chat) y los programas de diseño;
//! - `atlas`: ATLAS de siempre (la web), en su propia ventana;
//! - `isla`: la isla D, que se esconde arriba y baja brillando cuando algo te necesita;
//! - `chat`: «Pregúntale a ATLAS», panel junto al reloj (solo el Director);
//! - bandeja: el ícono D21 (y, para el Director, el del chat) junto al reloj.
//!
//! Arranca con Windows (solo la isla), no se abre dos veces y avisa de las versiones nuevas.

mod actualizar;
mod api;
mod canal;
mod clave;
mod descargas;
mod pantalla;
mod chat;
mod laura;
mod voz;
mod lienzo;
mod programas;
mod referencias;
mod ventanas;

use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{
    image::Image,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, Window, WindowEvent,
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

/// La dirección de ATLAS. Todo lo que el programa abre o pide va aquí.
pub const BASE: &str = "https://atlas-app.7iw1lw.easypanel.host";

const ATAJO_CHAT: &str = "ctrl+shift+space";

/// La isla pausada desde el launcher no vuelve a salir sola (ni al quitar una pantalla completa).
#[derive(Default)]
pub struct Isla {
    pub pausada: AtomicBool,
}

/// Los comandos son solo para las páginas propias del programa (el launcher y la isla). Las
/// ventanas de ATLAS y del chat son webs y no pueden usarlos.
pub(crate) fn solo_local(window: &Window) -> Result<(), String> {
    match window.label() {
        "isla" | "launcher" => Ok(()),
        _ => Err("No permitido.".into()),
    }
}

fn mostrar_launcher(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("launcher") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

// Asíncronos a propósito: en Windows, crear una ventana dentro de un comando síncrono deja el
// programa esperando y la ventana no aparece (piloto 0.2.0: «le di a ATLAS y no abrió»).
#[tauri::command]
async fn abrir_atlas(app: AppHandle, window: Window, ruta: Option<String>) -> Result<(), String> {
    solo_local(&window)?;
    ventanas::mostrar_atlas(&app, ruta.as_deref());
    Ok(())
}

#[tauri::command]
async fn abrir_chat(app: AppHandle, window: Window) -> Result<(), String> {
    solo_local(&window)?;
    ventanas::alternar_chat(&app);
    Ok(())
}

/// Dónde vive la isla: el punto medio de su borde de arriba, en píxeles de pantalla.
#[derive(serde::Deserialize)]
struct Ancla {
    x: f64,
    y: f64,
}

/// La isla cambia de tamaño con su contenido sin moverse de su sitio: crece desde su centro hacia
/// los lados y hacia abajo, sin salirse de la pantalla. `arriba`: pegada al borde de arriba (modo
/// «se esconde»); entonces solo se respeta la x del ancla.
#[tauri::command]
fn ajustar_isla(
    window: Window,
    ancho: f64,
    alto: f64,
    ancla: Option<Ancla>,
    arriba: Option<bool>,
) -> Result<(), String> {
    solo_local(&window)?;
    let ancho = ancho.clamp(40.0, 900.0);
    let alto = alto.clamp(4.0, 760.0);
    window.set_size(LogicalSize::new(ancho, alto)).map_err(|e| e.to_string())?;
    let monitores = window.available_monitors().unwrap_or_default();
    let dentro = |m: &&tauri::Monitor, x: f64, y: f64| {
        let (p, t) = (m.position(), m.size());
        x >= p.x as f64
            && x < (p.x + t.width as i32) as f64
            && y >= p.y as f64
            && y < (p.y + t.height as i32) as f64
    };
    let monitor = ancla
        .as_ref()
        .and_then(|a| monitores.iter().find(|m| dentro(m, a.x, a.y)).cloned())
        .or_else(|| window.primary_monitor().ok().flatten());
    if let Some(m) = monitor {
        let s = m.scale_factor();
        let (mx, my) = (m.position().x as f64, m.position().y as f64);
        let (mw, mh) = (m.size().width as f64, m.size().height as f64);
        let (w, h) = (ancho * s, alto * s);
        let cx = ancla.as_ref().map(|a| a.x).unwrap_or(mx + mw / 2.0);
        let top = if arriba.unwrap_or(false) {
            my
        } else {
            ancla.as_ref().map(|a| a.y).unwrap_or(my + 6.0 * s)
        };
        let x = (cx - w / 2.0).clamp(mx, (mx + mw - w).max(mx));
        let y = top.clamp(my, (my + mh - h).max(my));
        let _ = window.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
    }
    Ok(())
}

/// Arrastre propio de la isla: se mueve la ventana sin el arrastre de Windows, que en Windows 11
/// abre el panel de «acomodar ventanas» al acercarse al borde de arriba (piloto 2026-12-01).
#[tauri::command]
fn mover_isla(window: Window, x: i32, y: i32) -> Result<(), String> {
    solo_local(&window)?;
    window.set_position(PhysicalPosition::new(x, y)).map_err(|e| e.to_string())
}

#[tauri::command]
fn mostrar_isla(app: AppHandle, window: Window, visible: Option<bool>) -> Result<(), String> {
    solo_local(&window)?;
    let ver = visible.unwrap_or(true);
    app.state::<Isla>().pausada.store(!ver, Ordering::Relaxed);
    if let Some(isla) = app.get_webview_window("isla") {
        let _ = if ver { isla.show() } else { isla.hide() };
    }
    Ok(())
}

#[tauri::command]
fn arranque(app: AppHandle, window: Window, activo: Option<bool>) -> Result<bool, String> {
    solo_local(&window)?;
    let a = app.autolaunch();
    if let Some(v) = activo {
        let _ = if v { a.enable() } else { a.disable() };
    }
    a.is_enabled().map_err(|e| e.to_string())
}

/// El chat junto al reloj es solo del Director: la isla lo enciende cuando sabe el cargo.
#[tauri::command]
fn activar_chat(app: AppHandle, window: Window, activo: bool) -> Result<(), String> {
    solo_local(&window)?;
    let hay = app.tray_by_id("chat").is_some();
    if activo && !hay {
        let fijar = MenuItem::with_id(&app, "chat_fijar", "Fijar el chat (no se cierra solo)", true, None::<&str>)
            .map_err(|e| e.to_string())?;
        let cerrar = MenuItem::with_id(&app, "chat_cerrar", "Cerrar el chat", true, None::<&str>)
            .map_err(|e| e.to_string())?;
        let menu = Menu::with_items(&app, &[&fijar, &cerrar]).map_err(|e| e.to_string())?;
        let icono = Image::from_bytes(include_bytes!("../icons/chat.png")).map_err(|e| e.to_string())?;
        TrayIconBuilder::with_id("chat")
            .tooltip("Pregúntale a ATLAS  (Ctrl+Shift+Espacio)")
            .icon(icono)
            .menu(&menu)
            .show_menu_on_left_click(false)
            .on_menu_event(|app, e| match e.id().as_ref() {
                "chat_fijar" => {
                    let c = &app.state::<ventanas::Chat>().fijo;
                    c.store(!c.load(Ordering::Relaxed), Ordering::Relaxed);
                }
                "chat_cerrar" => {
                    if let Some(w) = app.get_webview_window("chat") {
                        let _ = w.hide();
                    }
                }
                _ => {}
            })
            .on_tray_icon_event(|tray, e| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = e
                {
                    ventanas::alternar_chat(tray.app_handle());
                }
            })
            .build(&app)
            .map_err(|e| e.to_string())?;
        let _ = app.global_shortcut().on_shortcut(ATAJO_CHAT, |app, _s, ev| {
            if ev.state == ShortcutState::Pressed {
                ventanas::alternar_chat(app);
            }
        });
    } else if !activo && hay {
        let _ = app.remove_tray_by_id("chat");
        let _ = app.global_shortcut().unregister(ATAJO_CHAT);
    }
    Ok(())
}

fn menu_bandeja(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let launcher = MenuItem::with_id(app, "launcher", "Abrir el D21 Launcher", true, None::<&str>)?;
    let atlas = MenuItem::with_id(app, "atlas", "Abrir ATLAS", true, None::<&str>)?;
    let hora = MenuItem::with_id(app, "silenciar_hora", "Silenciar la isla 1 hora", true, None::<&str>)?;
    let manana = MenuItem::with_id(app, "silenciar_manana", "Silenciar hasta mañana", true, None::<&str>)?;
    let volver = MenuItem::with_id(app, "quitar_silencio", "Quitar el silencio", true, None::<&str>)?;
    let centro = MenuItem::with_id(app, "centrar", "Volver la isla arriba al centro", true, None::<&str>)?;
    let desconectar = MenuItem::with_id(app, "desconectar", "Desconectar esta computadora", true, None::<&str>)?;
    let salir = MenuItem::with_id(app, "salir", "Salir", true, None::<&str>)?;
    let s1 = PredefinedMenuItem::separator(app)?;
    let s2 = PredefinedMenuItem::separator(app)?;
    Menu::with_items(
        app,
        &[&launcher, &atlas, &s1, &hora, &manana, &volver, &centro, &s2, &desconectar, &salir],
    )
}

pub fn run() {
    tauri::Builder::default()
        // Primero: si ya está abierto, abrirlo otra vez solo trae el launcher.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            mostrar_launcher(app);
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec!["--autostart"])))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(api::Conexion::default())
        .manage(actualizar::Pendiente::default())
        .manage(ventanas::Chat::default())
        .manage(descargas::Descargas::default())
        .manage(Isla::default())
        .invoke_handler(tauri::generate_handler![
            api::estado_conexion,
            api::pedir_codigo,
            api::revisar_codigo,
            api::api_get,
            api::api_post,
            api::desconectar,
            programas::programas,
            programas::abrir_programa,
            programas::instalar_programa,
            lienzo::lienzo_estado,
            lienzo::lienzo_instalar,
            lienzo::lienzo_abrir,
            lienzo::d21_estado,
            lienzo::d21_instalar,
            lienzo::d21_abrir,
            actualizar::estado_version,
            actualizar::instalar_version,
            abrir_atlas,
            abrir_chat,
            ajustar_isla,
            mover_isla,
            mostrar_isla,
            arranque,
            activar_chat,
        ])
        .setup(|app| {
            let handle = app.handle().clone();

            // Arranca con Windows la primera vez (se puede apagar desde el launcher).
            let marca = app.path().app_data_dir().ok().map(|d| d.join("arranque-inicial"));
            if let Some(m) = marca.filter(|m| !m.exists()) {
                let _ = app.autolaunch().enable();
                if let Some(d) = m.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                let _ = std::fs::write(m, "1");
            }

            // Abierto a mano: se ve el launcher. Al arrancar Windows: solo la isla.
            if !std::env::args().any(|a| a == "--autostart") {
                mostrar_launcher(&handle);
            }

            let mut bandeja = TrayIconBuilder::with_id("d21")
                .tooltip("D21 Launcher")
                .menu(&menu_bandeja(&handle)?)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id().as_ref() {
                    "launcher" => mostrar_launcher(app),
                    "atlas" => ventanas::mostrar_atlas(app, None),
                    "silenciar_hora" => {
                        let _ = app.emit_to("isla", "silenciar", "hora");
                    }
                    "silenciar_manana" => {
                        let _ = app.emit_to("isla", "silenciar", "manana");
                    }
                    "quitar_silencio" => {
                        let _ = app.emit_to("isla", "silenciar", "nada");
                    }
                    "centrar" => {
                        let _ = app.emit_to("isla", "centrar", ());
                    }
                    "desconectar" => {
                        clave::borrar();
                        let _ = app.emit("desconectada", ());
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
                        mostrar_launcher(tray.app_handle());
                    }
                });
            if let Some(icono) = app.default_window_icon() {
                bandeja = bandeja.icon(icono.clone());
            }
            bandeja.build(app)?;

            // El canal privado con el D21 Lienzo (fichas de ATLAS sin darle la clave).
            voz::migrar_llave();
            canal::abrir();
            pantalla::vigilar(handle.clone());
            actualizar::revisar_al_arrancar(handle);
            Ok(())
        })
        .on_window_event(|window, event| match (window.label(), event) {
            // Cerrar el launcher o ATLAS los esconde: el programa sigue con la isla y la bandeja.
            ("launcher" | "atlas", WindowEvent::CloseRequested { api, .. }) => {
                api.prevent_close();
                let _ = window.hide();
            }
            ("chat", WindowEvent::Focused(false)) => ventanas::chat_perdio_foco(window.app_handle()),
            _ => {}
        })
        .run(tauri::generate_context!())
        .expect("no se pudo arrancar el D21 Launcher");
}
