//! LA ISLA NO ESTORBA: si hay algo a pantalla completa (una presentación, un video, un juego) se
//! esconde, y vuelve sola al salir. Windows lo dice con `SHQueryUserNotificationState`, el mismo
//! aviso que usa para no mostrar notificaciones en esos momentos.

use std::time::Duration;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Manager};

#[cfg(windows)]
fn pantalla_ocupada() -> bool {
    use windows::Win32::UI::Shell::{
        SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE,
        QUNS_RUNNING_D3D_FULL_SCREEN,
    };
    match unsafe { SHQueryUserNotificationState() } {
        Ok(e) => e == QUNS_BUSY || e == QUNS_RUNNING_D3D_FULL_SCREEN || e == QUNS_PRESENTATION_MODE,
        Err(_) => false,
    }
}

#[cfg(not(windows))]
fn pantalla_ocupada() -> bool {
    false
}

/// Revisa cada 2 segundos y solo actúa cuando cambia.
pub fn vigilar(app: AppHandle) {
    std::thread::spawn(move || {
        let mut escondida = false;
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let ocupada = pantalla_ocupada();
            if ocupada == escondida {
                continue;
            }
            // Pausada desde el launcher: no vuelve a salir sola.
            if !ocupada && app.state::<crate::Isla>().pausada.load(Ordering::Relaxed) {
                escondida = false;
                continue;
            }
            if let Some(isla) = app.get_webview_window("isla") {
                let _ = if ocupada { isla.hide() } else { isla.show() };
                escondida = ocupada;
            }
        }
    });
}
