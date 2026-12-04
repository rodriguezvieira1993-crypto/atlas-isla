//! LAS VENTANAS QUE MUESTRAN ATLAS (la web del servidor): la grande, y el panel del chat que sale
//! junto al reloj. Se crean la primera vez que hacen falta.
//!
//! Ninguna de las dos tiene permisos sobre la computadora: son webs. Lo que sí se vigila es a
//! dónde navegan:
//! - un enlace a otra web se abre en el navegador de Windows;
//! - en el panel del chat, un enlace a ATLAS (una cuenta, una tarjeta) se abre en la ventana grande
//!   y el chat se queda donde está (`chat-director.tsx`, modo `enVentana`);
//! - las descargas avisan dentro de la ventana, con «Mostrar en la carpeta» (`descargas.rs`).

use crate::descargas;

use crate::BASE;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{
    AppHandle, Manager, PhysicalPosition, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};
use tauri_plugin_opener::OpenerExt;

/// El chat fijado no se cierra al hacer clic fuera.
#[derive(Default)]
pub struct Chat {
    pub fijo: AtomicBool,
}

fn es_de_atlas(url: &Url) -> bool {
    Url::parse(BASE)
        .map(|b| b.host_str() == url.host_str() && url.scheme() == "https")
        .unwrap_or(false)
}

fn abrir_fuera(app: &AppHandle, url: &Url) {
    let _ = app.opener().open_url(url.as_str(), None::<&str>);
}

/// La ventana grande de ATLAS, en la ruta pedida (`/agenda?tarjeta=…`).
pub fn mostrar_atlas(app: &AppHandle, ruta: Option<&str>) {
    let destino = ruta
        .filter(|r| r.starts_with('/') && !r.starts_with("//"))
        .and_then(|r| Url::parse(&format!("{BASE}{r}")).ok());
    let w = match app.get_webview_window("atlas") {
        Some(w) => {
            if let Some(u) = destino {
                let _ = w.navigate(u);
            }
            w
        }
        None => {
            let url = destino.unwrap_or_else(|| Url::parse(BASE).expect("BASE"));
            let h = app.clone();
            match WebviewWindowBuilder::new(app, "atlas", WebviewUrl::External(url))
                .title("ATLAS")
                .inner_size(1320.0, 840.0)
                .min_inner_size(900.0, 600.0)
                .center()
                .on_download(descargas::al_descargar)
                .on_navigation(move |u| {
                    if descargas::mostrar_si_es(&h, u) {
                        return false;
                    }
                    if es_de_atlas(u) || u.scheme() == "about" {
                        return true;
                    }
                    abrir_fuera(&h, u);
                    false
                })
                .build()
            {
                Ok(w) => w,
                Err(_) => return,
            }
        }
    };
    let _ = w.unminimize();
    let _ = w.show();
    let _ = w.set_focus();
}

/// El panel del chat: abajo a la derecha, encima de la barra de tareas (junto al reloj).
fn colocar_chat(w: &WebviewWindow) {
    if let Ok(Some(m)) = w.primary_monitor() {
        let s = m.scale_factor();
        let (ancho, alto) = (420.0 * s, 640.0 * s);
        let x = m.position().x as f64 + m.size().width as f64 - ancho - 12.0 * s;
        let y = m.position().y as f64 + m.size().height as f64 - alto - 60.0 * s;
        let _ = w.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
    }
}

fn crear_chat(app: &AppHandle) -> Option<WebviewWindow> {
    let url = Url::parse(&format!("{BASE}/isla/chat")).ok()?;
    let h = app.clone();
    WebviewWindowBuilder::new(app, "chat", WebviewUrl::External(url))
        .title("Pregúntale a ATLAS")
        .inner_size(420.0, 640.0)
        .resizable(false)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .on_download(descargas::al_descargar)
        .on_navigation(move |u| {
            if descargas::mostrar_si_es(&h, u) {
                return false;
            }
            if !es_de_atlas(u) {
                if u.scheme() == "about" {
                    return true;
                }
                abrir_fuera(&h, u);
                return false;
            }
            // El chat (y el inicio de sesión, si se cerró) se quedan aquí; lo demás va a ATLAS.
            let p = u.path();
            if p.starts_with("/isla/chat") || p.starts_with("/login") || p.starts_with("/auth") || p.starts_with("/api/") {
                return true;
            }
            let ruta = match u.query() {
                Some(q) => format!("{p}?{q}"),
                None => p.to_string(),
            };
            let h2 = h.clone();
            tauri::async_runtime::spawn(async move {
                mostrar_atlas(&h2, Some(&ruta));
            });
            false
        })
        .build()
        .ok()
}

/// Abre el panel del chat si está cerrado; lo cierra si está a la vista.
pub fn alternar_chat(app: &AppHandle) {
    let w = match app.get_webview_window("chat") {
        Some(w) => w,
        None => match crear_chat(app) {
            Some(w) => w,
            None => return,
        },
    };
    if w.is_visible().unwrap_or(false) {
        let _ = w.hide();
        return;
    }
    colocar_chat(&w);
    let _ = w.show();
    let _ = w.set_focus();
}

/// Clic fuera del panel: se cierra, salvo que esté fijado.
pub fn chat_perdio_foco(app: &AppHandle) {
    let fijo = app.state::<Chat>().fijo.load(Ordering::Relaxed);
    if !fijo {
        if let Some(w) = app.get_webview_window("chat") {
            let _ = w.hide();
        }
    }
}
