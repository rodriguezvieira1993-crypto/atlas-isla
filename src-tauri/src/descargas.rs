//! LAS DESCARGAS DE LAS VENTANAS DE ATLAS (2026-12-04).
//!
//! Antes la ventana le dejaba la descarga a WebView2, que la guardaba en Descargas sin un aviso
//! visible: parecía que no pasaba nada y se volvía a tocar «Descargar» (Alejandro bajó el mismo
//! video tres veces). Ahora la ventana avisa dentro de ATLAS: «Descargando…», luego «Descargado:
//! <nombre>» con «Mostrar en la carpeta», o que falló.
//!
//! El aviso es HTML que el launcher pone en la página (la web no recibe permisos). El botón navega
//! a una dirección propia (`/__d21/mostrar-descarga?n=…`) que la ventana intercepta y no abre: el
//! launcher marca el archivo en el Explorador. Solo se muestran archivos que bajó el launcher.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use tauri::webview::DownloadEvent;
use tauri::{AppHandle, Manager, Runtime, Url, Webview};
use tauri_plugin_opener::OpenerExt;

use crate::BASE;

const RUTA_MOSTRAR: &str = "/__d21/mostrar-descarga";

/// Los archivos que bajaron las ventanas en esta sesión (el aviso los nombra por su número).
#[derive(Default)]
pub struct Descargas {
    hechas: Mutex<Vec<PathBuf>>,
}

/// Lo que hacen las ventanas de ATLAS al descargar: dejar bajar el archivo y avisar.
pub fn al_descargar<R: Runtime>(w: Webview<R>, ev: DownloadEvent<'_>) -> bool {
    match ev {
        DownloadEvent::Requested { destination, .. } => {
            let texto = format!("Descargando {}…", nombre_de(destination));
            let _ = w.eval(&js_aviso(&texto, None, Tono::Normal));
        }
        DownloadEvent::Finished { path, success, .. } => {
            let js = match (success, path) {
                (true, Some(p)) => {
                    let texto = format!("Descargado: {} · en {}", nombre_de(&p), carpeta_de(&p));
                    let n = guardar(w.app_handle(), p);
                    js_aviso(&texto, n.map(|n| format!("{BASE}{RUTA_MOSTRAR}?n={n}")).as_deref(), Tono::Listo)
                }
                (true, None) => js_aviso("Descarga terminada · en Descargas", None, Tono::Listo),
                (false, _) => js_aviso("No se pudo descargar el archivo. Vuelve a intentarlo.", None, Tono::Error),
            };
            let _ = w.eval(&js);
        }
        _ => {}
    }
    true
}

/// Si la ventana va a `/__d21/mostrar-descarga?n=…`, marca ese archivo en el Explorador y avisa
/// que la navegación se corta (`true` = era el botón del aviso).
pub fn mostrar_si_es<R: Runtime>(app: &AppHandle<R>, url: &Url) -> bool {
    let Some(n) = numero_a_mostrar(url) else {
        return false;
    };
    let ruta = app
        .state::<Descargas>()
        .hechas
        .lock()
        .ok()
        .and_then(|h| h.get(n).cloned());
    if let Some(r) = ruta {
        let _ = app.opener().reveal_item_in_dir(r);
    }
    true
}

fn guardar<R: Runtime>(app: &AppHandle<R>, ruta: PathBuf) -> Option<usize> {
    let estado = app.state::<Descargas>();
    let mut hechas = estado.hechas.lock().ok()?;
    hechas.push(ruta);
    Some(hechas.len() - 1)
}

/// El número del archivo si la dirección es la del botón «Mostrar en la carpeta» (y de ATLAS).
fn numero_a_mostrar(url: &Url) -> Option<usize> {
    let base = Url::parse(BASE).ok()?;
    if url.scheme() != "https" || url.host_str() != base.host_str() || url.path() != RUTA_MOSTRAR {
        return None;
    }
    url.query_pairs().find(|(k, _)| k == "n").and_then(|(_, v)| v.parse().ok())
}

fn nombre_de(ruta: &Path) -> String {
    ruta.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "el archivo".into())
}

fn carpeta_de(ruta: &Path) -> String {
    ruta.parent()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "Descargas".into())
}

#[derive(Clone, Copy)]
enum Tono {
    Normal,
    Listo,
    Error,
}

/// El aviso: abajo al centro (a la derecha está la burbuja de ATLAS), uno a la vez. Los textos
/// viajan como JSON, así un nombre de archivo raro no rompe el script.
fn js_aviso(texto: &str, mostrar: Option<&str>, tono: Tono) -> String {
    let (borde, segundos) = match tono {
        Tono::Normal => ("#6d28d9", 0),
        Tono::Listo => ("#10b981", 12),
        Tono::Error => ("#f43f5e", 10),
    };
    let texto = serde_json::to_string(texto).unwrap_or_else(|_| "\"\"".into());
    let mostrar = serde_json::to_string(&mostrar).unwrap_or_else(|_| "null".into());
    format!(
        r#"(() => {{
  const id = "d21-descarga";
  document.getElementById(id)?.remove();
  const c = document.createElement("div");
  c.id = id;
  c.setAttribute("role", "status");
  c.style.cssText = "position:fixed;left:50%;bottom:24px;transform:translateX(-50%);z-index:2147483647;display:flex;align-items:center;gap:12px;max-width:90vw;padding:10px 12px 10px 14px;border-radius:12px;background:#140c22;border:1px solid {borde};color:#fff;font:500 13px Inter,system-ui,sans-serif;box-shadow:0 12px 32px rgba(0,0,0,.55)";
  const t = document.createElement("span");
  t.textContent = {texto};
  t.style.cssText = "overflow-wrap:anywhere";
  c.appendChild(t);
  const ir = {mostrar};
  if (ir) {{
    const b = document.createElement("button");
    b.type = "button";
    b.textContent = "Mostrar en la carpeta";
    b.style.cssText = "flex-shrink:0;cursor:pointer;border:0;border-radius:8px;padding:6px 10px;background:#10b981;color:#04130d;font:600 12px Inter,system-ui,sans-serif";
    b.onclick = () => {{ c.remove(); location.href = ir; }};
    c.appendChild(b);
  }}
  const x = document.createElement("button");
  x.type = "button";
  x.textContent = "×";
  x.title = "Cerrar";
  x.style.cssText = "flex-shrink:0;cursor:pointer;border:0;background:none;color:#a1a1aa;font-size:18px;line-height:1";
  x.onclick = () => c.remove();
  c.appendChild(x);
  document.body.appendChild(c);
  if ({segundos} > 0) setTimeout(() => c.remove(), {segundos} * 1000);
}})();"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_boton_del_aviso_se_reconoce_solo_en_atlas() {
        let ok = Url::parse(&format!("{BASE}{RUTA_MOSTRAR}?n=3")).unwrap();
        assert_eq!(numero_a_mostrar(&ok), Some(3));
        let otra = Url::parse(&format!("https://otra.web{RUTA_MOSTRAR}?n=3")).unwrap();
        assert_eq!(numero_a_mostrar(&otra), None);
        let sin_n = Url::parse(&format!("{BASE}{RUTA_MOSTRAR}")).unwrap();
        assert_eq!(numero_a_mostrar(&sin_n), None);
        let pagina = Url::parse(&format!("{BASE}/proyectos/beauty")).unwrap();
        assert_eq!(numero_a_mostrar(&pagina), None);
    }

    #[test]
    fn nombre_y_carpeta_del_archivo() {
        let p = PathBuf::from(r"C:\Users\Ana\Downloads\Manchas (1).mp4");
        assert_eq!(nombre_de(&p), "Manchas (1).mp4");
        assert_eq!(carpeta_de(&p), "Downloads");
        assert_eq!(nombre_de(Path::new("")), "el archivo");
    }

    #[test]
    fn el_aviso_escapa_el_texto() {
        let js = js_aviso("Descargado: a\"b</script>.png", Some("https://x/y?n=1"), Tono::Listo);
        assert!(js.contains(r#""Descargado: a\"b</script>.png""#));
        assert!(js.contains(r#"const ir = "https://x/y?n=1";"#));
        assert!(js.contains("12 * 1000"));
        let sin = js_aviso("Descargando…", None, Tono::Normal);
        assert!(sin.contains("const ir = null;"));
    }
}
