//! EL CANAL PRIVADO CON EL D21 LIENZO (Fase 2 de `docs/plan-laura-photocraft.html` en ATLAS).
//!
//! El D21 Lienzo (nuestra copia de PhotoCraft) nunca guarda la clave de ATLAS: le pide las cosas
//! al launcher por HTTP en `127.0.0.1`, con una llave propia que cambia cada vez que arranca el
//! launcher. Puerto y llave quedan en `%LOCALAPPDATA%\D21\Lienzo\canal.json`, carpeta del usuario.
//!
//! Desde 2026-12-18 el canal es de todos los programas D21 (`lienzo::APPS`): cada uno tiene su
//! `canal.json` en su carpeta (`D21\Montaje\canal.json`…) con el mismo puerto y SU llave. Por la llave
//! se sabe quién pide, y así los trabajos y los chats de Laura quedan con su programa.
//!
//! Cerrado a todo lo demás:
//! - solo escucha en 127.0.0.1 (nada desde otra computadora);
//! - exige `Authorization: Bearer <llave>` (otra persona o programa sin el archivo no entra);
//! - rechaza pedidos con `Origin` y con un `Host` que no sea el suyo: una página web abierta en el
//!   navegador no puede usarlo (ni directo ni con trucos de DNS).
//!
//! Rutas (v1):
//!   GET /v1/hola    → { launcher, conectada }
//!   GET /v1/fichas  → las fichas de ATLAS (`/api/isla/fichas`): Hoy · Semana · Asignadas
//!   GET  /v1/laura                    → { max, listo_para_laura, trabajos } (ver `laura.rs`)
//!   POST /v1/laura          {fichas}  → pone las fichas en cola para Laura
//!   POST /v1/laura/max      {max}     → cuántas hace a la vez (1 a 5)
//!   POST /v1/laura/<id>/cancelar · /quitar · /carpeta · /subir {nota}
//!   POST /v1/chat            {chat?, documento, texto, adjuntos, seleccion, ficha?} → manda un mensaje a Laura
//!   GET  /v1/chat/<id>                → la conversación (ver `chat.rs`)
//!   POST /v1/chat/<id>/detener · /subir {ficha, nota, archivo}
//!   GET  /v1/voz · POST /v1/voz/grabar · /parar · /cancelar   → notas de voz (ver `voz.rs`)

use crate::{api, chat, clave, laura, lienzo, referencias, voz};
use serde_json::{json, Value};
use std::path::PathBuf;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn archivo_canal(app: &lienzo::App) -> Option<PathBuf> {
    lienzo::carpeta_de(app).map(|c| c.join("canal.json"))
}

fn llave_nueva() -> String {
    let mut b = [0u8; 32];
    getrandom::getrandom(&mut b).expect("azar del sistema");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Compara sin cortar en el primer byte distinto (no deja adivinar la llave midiendo tiempos).
fn igual(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// De qué programa es la llave del pedido (None = de ninguno).
pub(crate) fn quien<'a>(auth: Option<&str>, llaves: &'a [(&'static str, String)]) -> Option<&'static str> {
    let k = auth.and_then(|a| a.strip_prefix("Bearer "))?.trim();
    llaves.iter().find(|(_, l)| igual(k, l)).map(|(id, _)| *id)
}

/// ¿Se atiende este pedido? Host propio, sin Origin y con la llave.
pub(crate) fn autorizado(
    host: Option<&str>,
    origin: Option<&str>,
    auth: Option<&str>,
    puerto: u16,
    llave: &str,
) -> bool {
    let host_ok = host.is_some_and(|h| h == format!("127.0.0.1:{puerto}") || h == format!("localhost:{puerto}"));
    let auth_ok = auth.and_then(|a| a.strip_prefix("Bearer ")).is_some_and(|k| igual(k.trim(), llave));
    host_ok && origin.is_none() && auth_ok
}

fn hecho(app: &str, r: Result<(), String>) -> (u16, Value) {
    match r {
        Ok(()) => (200, laura::estado_de(app)),
        Err(e) => (409, json!({ "error": "laura", "mensaje": e })),
    }
}

/// Las rutas de Laura: `/v1/laura`, `/v1/laura/max` y `/v1/laura/<id>/<acción>`.
fn atender_laura(app: &str, metodo: &str, resto: &str, cuerpo: &Value) -> (u16, Value) {
    let partes: Vec<&str> = resto.split('/').filter(|p| !p.is_empty()).collect();
    match (metodo, partes.as_slice()) {
        ("GET", []) => (200, laura::estado_de(app)),
        ("POST", []) => match cuerpo.get("fichas").and_then(Value::as_array) {
            Some(f) => match laura::encolar_de(app, f) {
                Ok(_) => (200, laura::estado_de(app)),
                Err(e) => (409, json!({ "error": "laura", "mensaje": e })),
            },
            None => (400, json!({ "error": "pedido", "mensaje": "Faltan las fichas." })),
        },
        ("POST", ["max"]) => match cuerpo.get("max").and_then(Value::as_u64) {
            Some(n) => {
                laura::fijar_max(n as usize);
                (200, laura::estado_de(app))
            }
            None => (400, json!({ "error": "pedido", "mensaje": "Falta el máximo." })),
        },
        ("POST", [id, accion]) if id.len() <= 80 => match *accion {
            "cancelar" => hecho(app, laura::cancelar(id)),
            "quitar" => hecho(app, laura::quitar(id)),
            "carpeta" => hecho(app, laura::abrir_carpeta(id)),
            "subir" => hecho(app, laura::subir(id, cuerpo.get("nota").and_then(Value::as_str).unwrap_or("").to_string())),
            _ => (404, json!({ "error": "no_existe" })),
        },
        _ => (404, json!({ "error": "no_existe" })),
    }
}

fn respuesta(r: Result<Value, String>, error: &str) -> (u16, Value) {
    match r {
        Ok(v) => (200, v),
        Err(e) => (409, json!({ "error": error, "mensaje": e })),
    }
}

/// Las rutas del chat: `/v1/chat` y `/v1/chat/<id>[/<acción>]`.
fn atender_chat(app: &str, metodo: &str, resto: &str, cuerpo: &Value) -> (u16, Value) {
    let partes: Vec<&str> = resto.split('/').filter(|p| !p.is_empty()).collect();
    match (metodo, partes.as_slice()) {
        ("POST", []) => respuesta(chat::enviar_de(app, cuerpo), "chat"),
        ("GET", [id]) => respuesta(chat::estado(id), "chat"),
        ("POST", [id, "detener"]) => respuesta(chat::detener(id), "chat"),
        ("POST", [id, "subir"]) => respuesta(chat::subir(id, cuerpo), "chat"),
        _ => (404, json!({ "error": "no_existe" })),
    }
}

/// Las rutas de las notas de voz.
fn atender_voz(metodo: &str, resto: &str) -> (u16, Value) {
    match (metodo, resto.trim_matches('/')) {
        ("GET", "") => (200, voz::estado()),
        ("POST", "grabar") => respuesta(voz::grabar(), "voz"),
        ("POST", "parar") => respuesta(voz::parar(), "voz"),
        ("POST", "cancelar") => {
            voz::cancelar();
            (200, voz::estado())
        }
        _ => (404, json!({ "error": "no_existe" })),
    }
}

/// Un error al hablar con ATLAS, dicho como lo entiende el Lienzo.
fn error_atlas(e: String) -> (u16, Value) {
    match e.as_str() {
        "desconectada" => (401, json!({ "error": "desconectada", "mensaje": "Conecta el D21 Launcher a ATLAS." })),
        "sin_red" => (503, json!({ "error": "sin_red", "mensaje": "Sin conexión con ATLAS." })),
        _ => (502, json!({ "error": "atlas", "mensaje": e })),
    }
}

/// Lo que responde cada ruta: (estado HTTP, cuerpo).
async fn atender(app: &str, metodo: &str, ruta: &str, cuerpo: &Value) -> (u16, Value) {
    if let Some(resto) = ruta.strip_prefix("/v1/laura") {
        if resto.is_empty() || resto.starts_with('/') {
            return atender_laura(app, metodo, resto, cuerpo);
        }
    }
    if let Some(resto) = ruta.strip_prefix("/v1/chat") {
        if resto.is_empty() || resto.starts_with('/') {
            return atender_chat(app, metodo, resto, cuerpo);
        }
    }
    if let Some(resto) = ruta.strip_prefix("/v1/voz") {
        if resto.is_empty() || resto.starts_with('/') {
            return atender_voz(metodo, resto);
        }
    }
    match (metodo, ruta) {
        // Las referencias de una ficha (al desplegarla en el panel). POST con cuerpo: el canal no
        // lee la dirección más allá de la ruta.
        ("POST", "/v1/fichas/referencias") => {
            let card = cuerpo.get("card").and_then(Value::as_str).unwrap_or("");
            match referencias::lista(card).await {
                Ok(v) if v.get("error").is_some() => (403, v),
                Ok(v) => (200, v),
                Err(e) => error_atlas(e),
            }
        }
        // Un archivo de referencia (o su miniatura con `mini`): el launcher lo baja a su caché y
        // le devuelve al Lienzo la ruta local.
        ("POST", "/v1/fichas/referencias/archivo") => {
            let txt = |k: &str| cuerpo.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            let mini = cuerpo.get("mini").and_then(Value::as_u64).map(|m| m.min(1600) as u32);
            match referencias::archivo(&txt("card"), &txt("id"), mini, &txt("nombre")).await {
                Ok(f) => (200, json!({ "ruta": f.to_string_lossy() })),
                Err(e) => error_atlas(e),
            }
        }
        ("GET", "/v1/hola") => (200, json!({ "launcher": VERSION, "conectada": clave::leer().is_some() })),
        ("GET", "/v1/fichas") => match api::pedido(reqwest::Method::GET, "/api/isla/fichas", None).await {
            Ok(v) if v.get("error").is_some() => (403, v),
            Ok(v) => (200, v),
            Err(e) if e == "desconectada" => {
                (401, json!({ "error": "desconectada", "mensaje": "Conecta el D21 Launcher a ATLAS." }))
            }
            Err(e) if e == "sin_red" => (503, json!({ "error": "sin_red", "mensaje": "Sin conexión con ATLAS." })),
            Err(e) => (502, json!({ "error": "atlas", "mensaje": e })),
        },
        _ => (404, json!({ "error": "no_existe" })),
    }
}

fn cabecera<'a>(r: &'a tiny_http::Request, nombre: &str) -> Option<&'a str> {
    r.headers()
        .iter()
        .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(nombre))
        .map(|h| h.value.as_str())
}

fn responder(r: tiny_http::Request, estado: u16, cuerpo: &Value) {
    let tipo = tiny_http::Header::from_bytes("Content-Type", "application/json; charset=utf-8").expect("cabecera");
    let cache = tiny_http::Header::from_bytes("Cache-Control", "no-store").expect("cabecera");
    let res = tiny_http::Response::from_string(cuerpo.to_string())
        .with_status_code(estado)
        .with_header(tipo)
        .with_header(cache);
    let _ = r.respond(res);
}

/// Atiende pedidos hasta que se cierre el programa. Cada pedido en su hilo: uno lento (ATLAS
/// tardando) no frena al siguiente.
pub(crate) fn servir(server: tiny_http::Server, puerto: u16, llaves: Vec<(&'static str, String)>) {
    let llaves = std::sync::Arc::new(llaves);
    for r in server.incoming_requests() {
        let llaves = llaves.clone();
        std::thread::spawn(move || {
            let mut r = r;
            let auth = cabecera(&r, "Authorization");
            let Some(app) = quien(auth, &llaves) else {
                return responder(r, 403, &json!({ "error": "no_autorizado" }));
            };
            let llave = llaves.iter().find(|(id, _)| *id == app).map(|(_, l)| l.clone()).unwrap_or_default();
            if !autorizado(cabecera(&r, "Host"), cabecera(&r, "Origin"), auth, puerto, &llave) {
                return responder(r, 403, &json!({ "error": "no_autorizado" }));
            }
            let metodo = r.method().as_str().to_string();
            let ruta = r.url().split('?').next().unwrap_or("").to_string();
            // El cuerpo (solo JSON, hasta 1 MB): las fichas que se le pasan a Laura.
            let mut texto = String::new();
            {
                use std::io::Read;
                let _ = r.as_reader().take(1_000_000).read_to_string(&mut texto);
            }
            let entrada: Value = serde_json::from_str(&texto).unwrap_or(Value::Null);
            let (estado, cuerpo) = tauri::async_runtime::block_on(atender(app, &metodo, &ruta, &entrada));
            responder(r, estado, &cuerpo);
        });
    }
}

/// Abre el canal en un puerto libre y deja a cada programa D21 el puerto y SU llave.
pub fn abrir() {
    let Ok(server) = tiny_http::Server::http("127.0.0.1:0") else { return };
    let Some(puerto) = server.server_addr().to_ip().map(|a| a.port()) else { return };
    let mut llaves = Vec::new();
    for app in lienzo::APPS {
        let llave = llave_nueva();
        if let Some(f) = archivo_canal(app) {
            if let Some(d) = f.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let datos = json!({ "puerto": puerto, "llave": llave, "launcher": VERSION, "pid": std::process::id() });
            if std::fs::write(&f, datos.to_string()).is_err() {
                continue;
            }
        }
        llaves.push((app.id, llave));
    }
    if llaves.is_empty() {
        return;
    }
    std::thread::spawn(move || servir(server, puerto, llaves));
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::io::{Read, Write};

    #[test]
    fn solo_con_host_propio_sin_origin_y_con_llave() {
        let k = "abc123";
        assert!(autorizado(Some("127.0.0.1:5000"), None, Some("Bearer abc123"), 5000, k));
        assert!(autorizado(Some("localhost:5000"), None, Some("Bearer abc123"), 5000, k));
        assert!(!autorizado(Some("127.0.0.1:5000"), None, Some("Bearer abc124"), 5000, k));
        assert!(!autorizado(Some("127.0.0.1:5000"), None, Some("abc123"), 5000, k));
        assert!(!autorizado(Some("127.0.0.1:5000"), None, None, 5000, k));
        assert!(!autorizado(Some("127.0.0.1:5000"), Some("https://pagina.com"), Some("Bearer abc123"), 5000, k));
        assert!(!autorizado(Some("atacante.com:5000"), None, Some("Bearer abc123"), 5000, k));
        assert!(!autorizado(None, None, Some("Bearer abc123"), 5000, k));
    }

    #[test]
    fn la_llave_dice_quien_pide() {
        let llaves = vec![("lienzo", "a".repeat(64)), ("filmcraft", "b".repeat(64))];
        assert_eq!(quien(Some(&format!("Bearer {}", "a".repeat(64))), &llaves), Some("lienzo"));
        assert_eq!(quien(Some(&format!("Bearer {}", "b".repeat(64))), &llaves), Some("filmcraft"));
        assert_eq!(quien(Some("Bearer c"), &llaves), None);
        assert_eq!(quien(None, &llaves), None);
    }

    #[test]
    fn llaves_distintas_y_largas() {
        let (a, b) = (llave_nueva(), llave_nueva());
        assert_eq!(a.len(), 64);
        assert_ne!(a, b);
    }

    fn pedir(puerto: u16, extra: &str) -> String {
        let mut s = std::net::TcpStream::connect(("127.0.0.1", puerto)).unwrap();
        write!(s, "GET /v1/hola HTTP/1.1\r\nHost: 127.0.0.1:{puerto}\r\nConnection: close\r\n{extra}\r\n").unwrap();
        let mut r = String::new();
        s.read_to_string(&mut r).unwrap();
        r
    }

    #[test]
    fn el_servidor_de_verdad() {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let puerto = server.server_addr().to_ip().unwrap().port();
        std::thread::spawn(move || servir(server, puerto, vec![("lienzo", "llave-de-prueba".into()), ("filmcraft", "llave-montaje".into())]));
        let ok = pedir(puerto, "Authorization: Bearer llave-de-prueba\r\n");
        assert!(ok.starts_with("HTTP/1.1 200"), "{ok}");
        assert!(ok.contains("\"launcher\""));
        assert!(pedir(puerto, "Authorization: Bearer otra\r\n").starts_with("HTTP/1.1 403"));
        assert!(pedir(puerto, "Authorization: Bearer llave-montaje\r\n").starts_with("HTTP/1.1 200"), "cada programa con su llave");
        assert!(pedir(puerto, "Authorization: Bearer llave-de-prueba\r\nOrigin: https://x.com\r\n").starts_with("HTTP/1.1 403"));
    }
}
