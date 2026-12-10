//! LA CONVERSACIÓN CON ATLAS. Todo pedido sale de aquí (Rust), nunca de la página de la isla:
//! así la clave no pasa por JavaScript y no hace falta abrir permisos de red a la página.
//!
//! Conexión por código, como un televisor (ver `docs/plan-isla-escritorio.md` en ATLAS):
//! 1. `pedir_codigo`: ATLAS da un código y un secreto de sondeo; la isla abre la página de
//!    aprobación en la ventana de ATLAS del propio programa (ahí inicia sesión cada persona).
//! 2. `revisar_codigo`: se pregunta si la persona ya aprobó; al aprobar llega la clave y se guarda.
//! 3. `api_get` / `api_post`: pedidos con la clave. Un 401 = la desconectaron: se borra la clave.

use crate::{clave, solo_local, BASE};
use serde_json::{json, Value};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tauri::{State, Window};

/// El código que se está esperando que aprueben: (código, secreto de sondeo).
#[derive(Default)]
pub struct Conexion(Mutex<Option<(String, String)>>);

fn cliente() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(25))
            .user_agent(concat!("ATLAS-para-Windows/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("cliente http")
    })
}

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Las únicas rutas a las que la isla puede pedir cosas.
fn ruta_valida(ruta: &str) -> bool {
    ruta.starts_with("/api/isla/") && !ruta.contains("..") && !ruta.contains("://")
}

fn nombre_equipo() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Computadora".into())
}

#[tauri::command]
pub fn estado_conexion(window: Window) -> Result<bool, String> {
    solo_local(&window)?;
    Ok(clave::leer().is_some())
}

#[tauri::command]
pub async fn pedir_codigo(
    window: Window,
    conexion: State<'_, Conexion>,
) -> Result<Value, String> {
    solo_local(&window)?;
    let r = cliente()
        .post(format!("{BASE}/api/isla/codigo"))
        .header("x-isla-version", VERSION)
        .json(&json!({ "nombreEquipo": nombre_equipo() }))
        .send()
        .await
        .map_err(|_| "Sin conexión con ATLAS. Revisa el internet.".to_string())?;
    if !r.status().is_success() {
        return Err("ATLAS no pudo dar un código ahora. Intenta en un momento.".into());
    }
    let j: Value = r.json().await.map_err(|_| "Respuesta inválida de ATLAS.".to_string())?;
    let (Some(codigo), Some(sondeo)) = (j["codigo"].as_str(), j["sondeo"].as_str()) else {
        return Err("Respuesta inválida de ATLAS.".into());
    };
    *conexion.0.lock().map_err(|_| "error interno")? = Some((codigo.into(), sondeo.into()));
    Ok(json!({
        "codigo": codigo,
        "ruta": format!("/isla/conectar?codigo={codigo}"),
        "venceAt": j["venceAt"],
    }))
}

/// "esperando" | "vencido" | "listo"
#[tauri::command]
pub async fn revisar_codigo(window: Window, conexion: State<'_, Conexion>) -> Result<String, String> {
    solo_local(&window)?;
    let Some((codigo, sondeo)) = conexion.0.lock().map_err(|_| "error interno")?.clone() else {
        return Ok("vencido".into());
    };
    let r = cliente()
        .post(format!("{BASE}/api/isla/token"))
        .header("x-isla-version", VERSION)
        .json(&json!({ "codigo": codigo, "sondeo": sondeo }))
        .send()
        .await
        .map_err(|_| "Sin conexión con ATLAS.".to_string())?;
    match r.status().as_u16() {
        202 => Ok("esperando".into()),
        200 => {
            let j: Value = r.json().await.map_err(|_| "Respuesta inválida de ATLAS.".to_string())?;
            let c = j["clave"].as_str().ok_or("Respuesta inválida de ATLAS.")?;
            clave::guardar(c)?;
            *conexion.0.lock().map_err(|_| "error interno")? = None;
            Ok("listo".into())
        }
        _ => {
            *conexion.0.lock().map_err(|_| "error interno")? = None;
            Ok("vencido".into())
        }
    }
}

pub(crate) async fn pedido(metodo: reqwest::Method, ruta: &str, cuerpo: Option<Value>) -> Result<Value, String> {
    if !ruta_valida(ruta) {
        return Err("Ruta no permitida.".into());
    }
    let Some(c) = clave::leer() else {
        return Err("desconectada".into());
    };
    let mut req = cliente()
        .request(metodo, format!("{BASE}{ruta}"))
        .bearer_auth(c)
        .header("x-isla-version", VERSION);
    if let Some(b) = cuerpo {
        req = req.json(&b);
    }
    // "sin_red" lo entiende la isla: sigue con lo último que sabía.
    let r = req.send().await.map_err(|_| "sin_red".to_string())?;
    if r.status().as_u16() == 401 {
        // La desconectaron desde Admin (o la persona ya no existe): fuera la clave.
        clave::borrar();
        return Err("desconectada".into());
    }
    if r.status().is_server_error() {
        return Err("sin_red".into());
    }
    r.json().await.map_err(|_| "Respuesta inválida de ATLAS.".to_string())
}

/// Baja un ARCHIVO de ATLAS (no JSON): las referencias de una ficha. Devuelve los bytes y su tipo.
/// `tope` = lo más que se acepta, en bytes: una referencia enorme no llena el disco.
pub(crate) async fn bajar(ruta: &str, tope: u64) -> Result<(Vec<u8>, String), String> {
    if !ruta_valida(ruta) {
        return Err("Ruta no permitida.".into());
    }
    let Some(c) = clave::leer() else {
        return Err("desconectada".into());
    };
    let r = cliente()
        .get(format!("{BASE}{ruta}"))
        .bearer_auth(c)
        .header("x-isla-version", VERSION)
        .timeout(Duration::from_secs(120))
        .send()
        .await
        .map_err(|_| "sin_red".to_string())?;
    let estado = r.status().as_u16();
    if estado == 401 {
        clave::borrar();
        return Err("desconectada".into());
    }
    if !r.status().is_success() {
        let m = r.text().await.unwrap_or_default();
        let m = m.trim().chars().take(200).collect::<String>();
        return Err(if m.is_empty() { format!("ATLAS respondió {estado}.") } else { m });
    }
    if r.content_length().is_some_and(|n| n > tope) {
        return Err("El archivo es demasiado grande.".into());
    }
    let tipo = r
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let bytes = r.bytes().await.map_err(|_| "sin_red".to_string())?;
    if bytes.len() as u64 > tope {
        return Err("El archivo es demasiado grande.".into());
    }
    Ok((bytes.to_vec(), tipo))
}

#[tauri::command]
pub async fn api_get(window: Window, ruta: String) -> Result<Value, String> {
    solo_local(&window)?;
    pedido(reqwest::Method::GET, &ruta, None).await
}

#[tauri::command]
pub async fn api_post(window: Window, ruta: String, cuerpo: Value) -> Result<Value, String> {
    solo_local(&window)?;
    pedido(reqwest::Method::POST, &ruta, Some(cuerpo)).await
}

#[tauri::command]
pub fn desconectar(window: Window) -> Result<(), String> {
    solo_local(&window)?;
    clave::borrar();
    Ok(())
}
