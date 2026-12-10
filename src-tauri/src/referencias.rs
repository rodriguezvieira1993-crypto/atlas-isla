//! LAS REFERENCIAS DE UNA FICHA (2026-12-10, Alejandro: «que se pueda ver el material de
//! referencia que se subió, y que Laura lo tome»).
//!
//! ATLAS junta en una lista lo que subió el equipo, el ejemplo visual de la IA, lo adjuntado en la
//! revisión del arte y el material de la pieza (`/api/isla/fichas/referencias`). Aquí:
//!
//! - `lista`: la lista, para el panel del D21 Lienzo al desplegar una ficha.
//! - `archivo`: baja un archivo (o su miniatura) a una caché local y le da al Lienzo la RUTA: el
//!   canal solo habla JSON y el Lienzo está en la misma computadora.
//! - `para_laura`: antes de que Laura empiece, baja las imágenes a `referencia/` del trabajo para
//!   que las tenga a mano (y se las nombra en el encargo).

use crate::api;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Lo más que se baja por archivo: una foto de cámara ronda 8–15 MB.
const TOPE: u64 = 40 * 1024 * 1024;
/// Las imágenes que se le pasan a Laura, como mucho.
const MAX_PARA_LAURA: usize = 12;

/// El id de una pieza en ATLAS (uuid).
fn card_valida(card: &str) -> bool {
    card.len() == 36 && card.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// El id opaco de una referencia (`e:archivo.png`, `x:0`, `r:<drive>`, `m:<drive>`). ATLAS lo valida
/// de verdad; aquí solo se impide que traiga algo que rompa la dirección.
fn id_valido(id: &str) -> bool {
    !id.is_empty() && id.len() <= 200 && id.chars().all(|c| c.is_ascii_alphanumeric() || "_.:-".contains(c))
}

fn ruta_atlas(card: &str, id: Option<&str>, mini: Option<u32>) -> String {
    let mut r = format!("/api/isla/fichas/referencias?card={card}");
    if let Some(id) = id {
        r.push_str(&format!("&id={id}"));
    }
    if let Some(m) = mini {
        r.push_str(&format!("&mini={m}"));
    }
    r
}

pub async fn lista(card: &str) -> Result<Value, String> {
    if !card_valida(card) {
        return Err("Ficha inválida.".into());
    }
    api::pedido(reqwest::Method::GET, &ruta_atlas(card, None, None), None).await
}

/// La extensión según el tipo que manda ATLAS (si no se sabe, la del nombre que se pidió).
fn extension(tipo: &str, nombre: &str) -> String {
    let t = tipo.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    let por_tipo = match t.as_str() {
        "image/jpeg" => Some("jpg"),
        "image/png" => Some("png"),
        "image/webp" => Some("webp"),
        "image/gif" => Some("gif"),
        "image/avif" => Some("avif"),
        "application/pdf" => Some("pdf"),
        "video/mp4" => Some("mp4"),
        "video/quicktime" => Some("mov"),
        _ => None,
    };
    if let Some(e) = por_tipo {
        return e.into();
    }
    Path::new(nombre)
        .extension()
        .and_then(|e| e.to_str())
        .filter(|e| e.len() <= 5 && e.chars().all(|c| c.is_ascii_alphanumeric()))
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_else(|| "bin".into())
}

/// Un nombre de archivo seguro en Windows, con lo legible del original.
fn nombre_seguro(nombre: &str) -> String {
    let base: String = Path::new(nombre)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("referencia")
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect();
    let base = base.trim_matches('-');
    let corto: String = base.chars().take(50).collect();
    if corto.is_empty() { "referencia".into() } else { corto }
}

fn cache() -> Option<PathBuf> {
    crate::laura::base().map(|b| b.join("referencias"))
}

/// Baja el archivo (o su miniatura de `mini` px) a la caché y devuelve su ruta. Lo ya bajado no se
/// vuelve a pedir: la clave es la ficha + el id + el tamaño.
pub async fn archivo(card: &str, id: &str, mini: Option<u32>, nombre: &str) -> Result<PathBuf, String> {
    if !card_valida(card) || !id_valido(id) {
        return Err("Referencia inválida.".into());
    }
    let mini = mini.map(|m| m.clamp(64, 1600));
    let carpeta = cache().ok_or("No encontré la carpeta del D21 Lienzo.")?.join(card);
    let huella = {
        let mut h = Sha256::new();
        h.update(format!("{id}|{mini:?}").as_bytes());
        h.finalize().iter().take(8).map(|b| format!("{b:02x}")).collect::<String>()
    };
    if let Ok(rd) = std::fs::read_dir(&carpeta) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().starts_with(&huella) {
                return Ok(e.path());
            }
        }
    }
    let (bytes, tipo) = api::bajar(&ruta_atlas(card, Some(id), mini), TOPE).await?;
    std::fs::create_dir_all(&carpeta).map_err(|_| "No pude crear la carpeta de referencias.")?;
    let f = carpeta.join(format!("{huella}-{}.{}", nombre_seguro(nombre), extension(&tipo, nombre)));
    std::fs::write(&f, bytes).map_err(|_| "No pude guardar la referencia.")?;
    Ok(f)
}

/// Una referencia que quedó en la carpeta del trabajo de Laura.
pub struct ParaLaura {
    pub origen: String,
    pub nombre: String,
    pub archivo: String,
}

/// Qué es cada origen, dicho para Laura.
pub fn origen_legible(o: &str) -> &'static str {
    match o {
        "equipo" => "subida por el equipo en la tarjeta",
        "ejemplo" => "ejemplo visual generado por IA desde el brief (guía de idea, no la pieza)",
        "revision" => "adjuntada al revisar el arte",
        "material" => "material asignado a la pieza",
        _ => "referencia",
    }
}

/// Antes de que Laura empiece: baja las IMÁGENES de la ficha a `<carpeta>/referencia/`. Nunca
/// frena el trabajo: si ATLAS o Drive fallan, Laura sigue con lo que haya y se le dice.
/// Devuelve lo bajado y lo que quedó fuera (videos, PDF, lo que falló).
pub fn para_laura(ficha: &Value, carpeta: &Path) -> (Vec<ParaLaura>, Vec<String>) {
    let card = ficha.get("id").and_then(Value::as_str).unwrap_or("").to_string();
    let mut bajadas = vec![];
    let mut fuera = vec![];
    if !card_valida(&card) {
        return (bajadas, fuera);
    }
    let lista = match tauri::async_runtime::block_on(lista(&card)) {
        Ok(v) => v,
        Err(e) => {
            fuera.push(format!("No se pudo pedir la lista de referencias a ATLAS ({e})."));
            return (bajadas, fuera);
        }
    };
    if lista.get("driveFallo").and_then(Value::as_bool) == Some(true) {
        fuera.push("Drive no respondió: puede faltar lo adjuntado en la revisión o el material de la pieza.".into());
    }
    let destino = carpeta.join("referencia");
    let refs = lista.get("referencias").and_then(Value::as_array).cloned().unwrap_or_default();
    for r in refs {
        let txt = |k: &str| r.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let (id, nombre, origen) = (txt("id"), txt("nombre"), txt("origen"));
        let imagen = r.get("imagen").and_then(Value::as_bool).unwrap_or(false);
        if !imagen {
            fuera.push(format!("«{nombre}» ({}): no es una imagen, está en ATLAS.", origen_legible(&origen)));
            continue;
        }
        if bajadas.len() >= MAX_PARA_LAURA {
            fuera.push(format!("«{nombre}»: no se bajó (tope de {MAX_PARA_LAURA} imágenes)."));
            continue;
        }
        match tauri::async_runtime::block_on(archivo(&card, &id, None, &nombre)) {
            Ok(f) => {
                let _ = std::fs::create_dir_all(&destino);
                let nombre_local = format!(
                    "{:02}-{}.{}",
                    bajadas.len() + 1,
                    nombre_seguro(&nombre),
                    f.extension().and_then(|e| e.to_str()).unwrap_or("bin")
                );
                if std::fs::copy(&f, destino.join(&nombre_local)).is_ok() {
                    bajadas.push(ParaLaura { origen, nombre, archivo: format!("referencia/{nombre_local}") });
                } else {
                    fuera.push(format!("«{nombre}»: no se pudo copiar a la carpeta del trabajo."));
                }
            }
            Err(e) => fuera.push(format!("«{nombre}»: no se pudo bajar ({e}).")),
        }
    }
    (bajadas, fuera)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn valida_ficha_e_id() {
        assert!(card_valida("0a1b2c3d-0000-4000-8000-0123456789ab"));
        assert!(!card_valida("../../x"));
        assert!(id_valido("e:abc-1-0.png"));
        assert!(id_valido("r:1AbC_dEf-GhI"));
        assert!(!id_valido("e:a/b.png"));
        assert!(!id_valido("x:1&mini=9"));
        assert!(!id_valido(""));
    }

    #[test]
    fn nombres_y_extensiones() {
        assert_eq!(nombre_seguro("Goma recapada (final).PNG"), "Goma-recapada--final");
        assert_eq!(nombre_seguro("..\\..\\x"), "x");
        assert_eq!(nombre_seguro(""), "referencia");
        assert_eq!(extension("image/webp", "a.png"), "webp");
        assert_eq!(extension("application/octet-stream", "foto.JPG"), "jpg");
        assert_eq!(extension("", "sin-extension"), "bin");
    }

    #[test]
    fn ruta_hacia_atlas() {
        let c = "0a1b2c3d-0000-4000-8000-0123456789ab";
        assert_eq!(ruta_atlas(c, None, None), format!("/api/isla/fichas/referencias?card={c}"));
        assert_eq!(ruta_atlas(c, Some("x:0"), Some(320)), format!("/api/isla/fichas/referencias?card={c}&id=x:0&mini=320"));
    }
}
