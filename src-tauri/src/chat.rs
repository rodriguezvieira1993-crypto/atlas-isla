//! EL CHAT CON LAURA EN EL D21 LIENZO (Fase 5 de `docs/plan-laura-photocraft.html` en ATLAS).
//!
//! El Director le escribe a Laura desde el panel ATLAS del Lienzo: texto, notas de voz (se
//! transcriben con Groq, ver `voz.rs`), imágenes, PDF, enlaces y «usar la selección». Laura trabaja
//! EN VIVO sobre el documento abierto: Claude Code corre con un solo conector, `photocraft-cli mcp
//! --bridge` del Lienzo, que entra a la ventana abierta: el Lienzo enciende el permiso de agentes al
//! usar el chat y publica su puerto y su llave en `PhotoCraftData\agent-connection.json`. Cada cambio queda en el Historial del documento; «Deshacer todo» lo hace el Lienzo
//! volviendo a la instantánea «Antes de Laura» que toma antes de cada mensaje.
//!
//! Desde 2026-12-18 también el D21 Montaje (FilmCraft): cada conversación sabe de qué programa es
//! (`programa`, id de `lienzo::APPS`) y usa el conector de ese programa (`filmcraft-cli mcp`,
//! con su `data\agent-connection.json`), que tiene las mismas herramientas base.
//!
//! Cada conversación: `%LOCALAPPDATA%\D21\<Programa>\chats\<id>\`
//!   chat.json   mensajes, estado y la sesión de Claude Code (para seguir la misma conversación)
//!   adjuntos/   copia de lo que adjuntó el Director (Laura lee de aquí)
//!   mcp.json    el conector del Lienzo
//!   laura.log   lo que dijo Claude Code en cada turno (para entender un error)

use crate::{laura, lienzo, voz};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};

const TOPE_ADJUNTOS: usize = 10;
const TOPE_BYTES_ADJUNTO: u64 = 60 * 1024 * 1024;
const TOPE_TEXTO: usize = 8_000;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Adjunto {
    pub nombre: String,
    /// "imagen" · "pdf" · "audio" · "archivo"
    pub tipo: String,
    pub ruta: String,
    #[serde(default)]
    pub transcripcion: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Mensaje {
    /// "tu" (el Director) · "laura" · "aviso" (algo que pasó: error, detenido)
    pub de: String,
    pub texto: String,
    #[serde(default)]
    pub adjuntos: Vec<Adjunto>,
    #[serde(default)]
    pub seleccion: bool,
    /// Pasos de Laura en este turno (herramientas que usó).
    #[serde(default)]
    pub pasos: u32,
    pub hora: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Chat {
    pub id: String,
    /// De qué programa D21 es («lienzo», «filmcraft»…). Las conversaciones viejas son del Lienzo.
    #[serde(default = "del_lienzo")]
    pub programa: String,
    pub documento: String,
    #[serde(default)]
    pub sesion: Option<String>,
    pub mensajes: Vec<Mensaje>,
    /// "lista" · "pensando"
    pub estado: String,
    #[serde(default)]
    pub paso: String,
    #[serde(default)]
    pub pasos: u32,
    /// null · "subiendo" · "subida" · "error"
    #[serde(default)]
    pub subida: Option<String>,
    #[serde(default)]
    pub subida_error: Option<String>,
    pub carpeta: String,
    pub creado: u64,
    #[serde(skip)]
    pid: Option<u32>,
    #[serde(skip)]
    detenido: bool,
}

fn chats() -> &'static Mutex<HashMap<String, Chat>> {
    static C: OnceLock<Mutex<HashMap<String, Chat>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

fn del_lienzo() -> String {
    "lienzo".into()
}

fn es_video(programa: &str) -> bool {
    programa == "filmcraft"
}

fn carpeta_chats(programa: &str) -> Option<PathBuf> {
    lienzo::app(programa).ok().and_then(|a| lienzo::carpeta_de(&a)).map(|b| b.join("chats"))
}

/// El nombre del conector en Claude Code: «lienzo», «montaje»… (sus herramientas: mcp__<nombre>__*).
fn conector(programa: &str) -> String {
    lienzo::app(programa).map(|a| a.carpeta.to_lowercase()).unwrap_or_else(|_| "lienzo".into())
}

fn guardar(c: &Chat) {
    if let Ok(t) = serde_json::to_string_pretty(c) {
        let _ = std::fs::write(Path::new(&c.carpeta).join("chat.json"), t);
    }
}

/// Un chat de la memoria o, si el launcher se reinició, de su carpeta.
fn cargar(id: &str) -> Option<Chat> {
    if id.is_empty() || id.len() > 80 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return None;
    }
    let mut m = chats().lock().unwrap();
    if let Some(c) = m.get(id) {
        return Some(c.clone());
    }
    // Si el launcher se reinició, se busca en la carpeta de cada programa D21.
    let txt = lienzo::APPS
        .iter()
        .filter_map(|a| carpeta_chats(a.id))
        .find_map(|c| std::fs::read_to_string(c.join(id).join("chat.json")).ok())?;
    let mut c: Chat = serde_json::from_str(&txt).ok()?;
    if c.estado == "pensando" {
        // El launcher se cerró a mitad de un turno.
        c.estado = "lista".into();
        c.paso.clear();
        c.mensajes.push(aviso("Se cerró el D21 Launcher mientras Laura trabajaba. Revisa el documento y pídeselo de nuevo si hace falta."));
        guardar(&c);
    }
    m.insert(id.to_string(), c.clone());
    Some(c)
}

fn con<F: FnOnce(&mut Chat)>(id: &str, f: F) {
    let mut m = chats().lock().unwrap();
    if let Some(c) = m.get_mut(id) {
        f(c);
        guardar(c);
    }
}

fn aviso(t: &str) -> Mensaje {
    Mensaje { de: "aviso".into(), texto: t.into(), adjuntos: vec![], seleccion: false, pasos: 0, hora: laura::ahora() }
}

fn texto(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string()
}

fn tipo_de(nombre: &str) -> &'static str {
    let n = nombre.to_ascii_lowercase();
    if laura::es_imagen(&n) || [".webp", ".gif", ".bmp", ".tif", ".tiff", ".psd", ".svg"].iter().any(|e| n.ends_with(e)) {
        "imagen"
    } else if n.ends_with(".pdf") {
        "pdf"
    } else if voz::es_audio(&n) {
        "audio"
    } else {
        "archivo"
    }
}

/// Un nombre de archivo sin rutas ni caracteres raros (y que no pise a otro).
fn nombre_limpio(original: &str, carpeta: &Path) -> String {
    let base: String = original
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') { c } else { '_' })
        .collect::<String>()
        .trim()
        .trim_start_matches('.')
        .chars()
        .take(80)
        .collect();
    let base = if base.is_empty() { "adjunto".to_string() } else { base };
    if !carpeta.join(&base).exists() {
        return base;
    }
    let (raiz, ext) = match base.rfind('.') {
        Some(i) if i > 0 => (&base[..i], &base[i..]),
        _ => (base.as_str(), ""),
    };
    (2..1000).map(|n| format!("{raiz} ({n}){ext}")).find(|n| !carpeta.join(n).exists()).unwrap_or(base.clone())
}

// ───────────────────────── Lo que ve el Lienzo ─────────────────────────

pub fn estado(id: &str) -> Result<Value, String> {
    let c = cargar(id).ok_or("Esa conversación no existe.")?;
    Ok(json!({
        "listo_para_laura": laura::claude_exe().is_some() && laura::tiene_agente_laura(),
        "voz": voz::hay_llave(),
        "chat": c,
    }))
}

// ───────────────────────── Mandar un mensaje ─────────────────────────

/// `{chat?, documento: {nombre, ancho, alto}, texto, adjuntos: [ruta], seleccion, ficha?}`.
/// Sin `chat` (o con uno que ya no existe) empieza una conversación nueva.
pub fn enviar(cuerpo: &Value) -> Result<Value, String> {
    enviar_de("lienzo", cuerpo)
}

pub fn enviar_de(programa: &str, cuerpo: &Value) -> Result<Value, String> {
    let app = lienzo::app(programa)?;
    if laura::claude_exe().is_none() {
        return Err("No encontré Claude Code en esta computadora.".into());
    }
    if !laura::tiene_agente_laura() {
        return Err("Laura no está instalada en esta computadora.".into());
    }
    let raiz = carpeta_chats(programa).ok_or_else(|| format!("No encontré la carpeta del {}.", app.nombre))?;
    let doc = cuerpo.get("documento").cloned().unwrap_or(Value::Null);
    let documento: String = texto(&doc, "nombre").chars().take(160).collect();
    let mensaje: String = texto(cuerpo, "texto").chars().take(TOPE_TEXTO).collect();
    let rutas: Vec<String> = cuerpo
        .get("adjuntos")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default();
    if mensaje.is_empty() && rutas.is_empty() {
        return Err("Escríbele algo a Laura o adjunta un archivo.".into());
    }
    if rutas.len() > TOPE_ADJUNTOS {
        return Err(format!("Hasta {TOPE_ADJUNTOS} archivos por mensaje."));
    }

    // La conversación (nueva o la de antes).
    let pedido = texto(cuerpo, "chat");
    let chat = match cargar(&pedido) {
        Some(c) => c,
        None => {
            let id = format!("{}-{:06x}", laura::ahora(), {
                let mut b = [0u8; 3];
                let _ = getrandom::getrandom(&mut b);
                u32::from_be_bytes([0, b[0], b[1], b[2]])
            });
            let carpeta = raiz.join(&id);
            std::fs::create_dir_all(carpeta.join("adjuntos")).map_err(|_| "No pude crear la carpeta del chat.")?;
            let c = Chat {
                id: id.clone(),
                programa: programa.to_string(),
                documento: documento.clone(),
                sesion: None,
                mensajes: vec![],
                estado: "lista".into(),
                paso: String::new(),
                pasos: 0,
                subida: None,
                subida_error: None,
                carpeta: carpeta.to_string_lossy().to_string(),
                creado: laura::ahora(),
                pid: None,
                detenido: false,
            };
            chats().lock().unwrap().insert(id, c.clone());
            c
        }
    };
    if chat.estado == "pensando" {
        return Err("Laura todavía está trabajando en lo anterior. Espera o pulsa «Detener».".into());
    }

    // Los adjuntos se copian a la carpeta del chat (Laura y el conector leen de ahí).
    let destino = Path::new(&chat.carpeta).join("adjuntos");
    let _ = std::fs::create_dir_all(&destino);
    let mut adjuntos = vec![];
    for r in &rutas {
        let origen = Path::new(r);
        let meta = std::fs::metadata(origen).map_err(|_| format!("No encontré el archivo {r}."))?;
        if !meta.is_file() {
            return Err(format!("{r} no es un archivo."));
        }
        if meta.len() > TOPE_BYTES_ADJUNTO {
            return Err(format!("{} pesa más de 60 MB.", origen.file_name().and_then(|n| n.to_str()).unwrap_or(r)));
        }
        let original = origen.file_name().and_then(|n| n.to_str()).unwrap_or("adjunto");
        let nombre = nombre_limpio(original, &destino);
        let copia = destino.join(&nombre);
        std::fs::copy(origen, &copia).map_err(|_| format!("No pude copiar {original}."))?;
        // Las notas de voz que grabó el launcher se mueven (no quedan sueltas).
        if voz::carpeta().is_some_and(|v| origen.parent() == Some(v.as_path())) {
            let _ = std::fs::remove_file(origen);
        }
        adjuntos.push(Adjunto {
            tipo: tipo_de(&nombre).into(),
            nombre,
            ruta: copia.to_string_lossy().to_string(),
            transcripcion: None,
        });
    }

    let seleccion = cuerpo.get("seleccion").and_then(Value::as_bool).unwrap_or(false);
    let id = chat.id.clone();
    con(&id, |c| {
        if !documento.is_empty() {
            c.documento = documento.clone();
        }
        c.mensajes.push(Mensaje { de: "tu".into(), texto: mensaje, adjuntos, seleccion, pasos: 0, hora: laura::ahora() });
        c.estado = "pensando".into();
        c.paso = "Leyendo tu mensaje".into();
        c.pasos = 0;
        c.detenido = false;
        c.subida = None;
        c.subida_error = None;
    });
    let ficha = cuerpo.get("ficha").cloned().unwrap_or(Value::Null);
    let id2 = id.clone();
    std::thread::spawn(move || turno(id2, doc, ficha));
    estado(&id)
}

/// Lo que Laura está haciendo, dicho para el Director.
fn etiqueta(herramienta: &str, entrada: &Value) -> String {
    let corta = herramienta.rsplit("__").next().unwrap_or(herramienta);
    match corta {
        "doc_inspect" | "session_list" => "Mirando las capas del documento".into(),
        "command_run" => match entrada.get("command").and_then(Value::as_str) {
            Some(c) => format!("Aplicando {c}"),
            None => "Aplicando un cambio".into(),
        },
        "command_batch" => {
            let n = entrada.get("commands").and_then(Value::as_array).map(Vec::len).unwrap_or(0);
            if n > 1 { format!("Aplicando {n} cambios") } else { "Aplicando cambios".into() }
        }
        "command_list" => "Buscando la herramienta justa".into(),
        "doc_place" | "doc_replace_smart_object" => "Colocando una imagen".into(),
        "doc_render_preview" | "render_preview" => "Revisando cómo quedó".into(),
        "doc_save" | "doc_export" | "doc_export_layers" => "Exportando".into(),
        "doc_new" | "doc_open" | "doc_select" | "doc_close" => "Preparando el documento".into(),
        "Read" => "Leyendo un archivo".into(),
        "Bash" | "PowerShell" => "Preparando material".into(),
        "WebFetch" | "WebSearch" => "Buscando referencias".into(),
        "Write" | "Edit" => "Tomando notas".into(),
        "Glob" | "Grep" => "Buscando en sus archivos".into(),
        "Skill" => "Repasando su receta".into(),
        _ => "Trabajando".into(),
    }
}

/// Las reglas del chat en el D21 Montaje (video): mismas herramientas base que el Lienzo.
fn reglas_video(carpeta: &str, raiz: &str, con: &str) -> String {
    format!(
        "Eres Laura y estás en el chat del D21 Montaje con Alejandro. Él te escribe desde el panel ATLAS del \
editor de video y te ve trabajar en vivo.\n\n\
CÓMO TRABAJAS EN ESTE CHAT\n\
1. Trabajas EN VIVO sobre el proyecto que Alejandro tiene abierto, con las herramientas del conector «{con}» \
(mcp__{con}__*). Empieza siempre con doc_inspect (proyecto y secuencia activa: pistas, clips, efectos) y aplica \
los cambios con command_run o command_batch (command_list te da los ids y parámetros). Para ver cómo quedó, \
render_frame en el segundo que te interese. Nada de fc.py, filmcraft-cli por consola ni ventanas nuevas de FilmCraft. \
Tu MANUAL_FILMCRAFT.md sigue valiendo (ticks, pistas libres, trampas conocidas).\n\
2. Cada cambio queda en el Historial (Ctrl+Z lo deshace). No guardes, no cierres y no sobrescribas el proyecto salvo \
que te lo pida. Si te pide hacerlo en una copia, dilo y trabaja en la copia.\n\
3. No exportes el video salvo que te lo pida: exportar es lento. Si te lo pide, exporta dentro de {carpeta}.\n\
4. Archivos: los adjuntos de Alejandro están en {carpeta}\\adjuntos. El conector solo lee dentro de {raiz} y solo \
escribe en {carpeta}: si necesitas algo de tu carpeta (marcas, logos, música), cópialo antes a {carpeta}\\insumos e \
impórtalo desde ahí con media_import.\n\
5. Tu respuesta va al chat del panel, que es angosto: corta, en español, tuteo neutral. Primero lo que hiciste en una \
lista de 2 a 6 líneas (qué clip, qué pista, qué cambio); al final, lo que falta o lo que necesitas de él. Si aprendes \
algo, anótalo en tu lista de siempre, pero aquí no hagas la retrospectiva larga.\n\
6. Si algo no se puede, dilo sin rodeos; nunca digas que quedó algo que no quedó.\n\n"
    )
}

/// Lo que se le dice a Laura en este turno.
pub(crate) fn pedido(c: &Chat, doc: &Value, ficha: &Value) -> String {
    let ultimo = c.mensajes.iter().rev().find(|m| m.de == "tu");
    let primero = c.sesion.is_none();
    let carpeta = &c.carpeta;
    let lienzo = lienzo::app(&c.programa)
        .ok()
        .and_then(|a| lienzo::carpeta_de(&a))
        .map(|b| b.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut s = String::new();
    if primero && es_video(&c.programa) {
        s.push_str(&reglas_video(carpeta, &lienzo, &conector(&c.programa)));
    } else if primero {
        s.push_str(&format!(
            "Eres Laura y estás en el chat del D21 Lienzo con Alejandro. Él te escribe desde el panel ATLAS del \
editor y te ve trabajar en vivo.\n\n\
CÓMO TRABAJAS EN ESTE CHAT\n\
1. Trabajas EN VIVO sobre el documento que Alejandro tiene abierto, con las herramientas del conector «lienzo» \
(mcp__lienzo__*). Empieza siempre con doc_inspect (capas, historial, selección) y aplica los cambios con \
command_run o command_batch (command_list te da los ids y parámetros). Nada de pc.py, photocraft-cli por consola ni \
ventanas nuevas de PhotoCraft.\n\
2. Cada cambio queda en el Historial (Ctrl+Z lo deshace) y el Lienzo guarda una instantánea «Antes de Laura» antes de \
cada mensaje. No guardes, no cierres y no sobrescribas el archivo del documento salvo que te lo pida. Si te pide \
hacerlo en una copia, duplica el documento y trabaja en la copia.\n\
3. Marca las capas que crees o cambies: su nombre termina en « · Laura».\n\
4. Archivos: los adjuntos de Alejandro están en {carpeta}\\adjuntos. El conector solo lee dentro de {lienzo} y solo \
escribe en {carpeta}: si necesitas algo de tu carpeta (marcas, logos, fotos), cópialo antes a {carpeta}\\insumos y \
colócalo desde ahí con doc_place.\n\
5. Tu respuesta va al chat del panel, que es angosto: corta, en español, tuteo neutral. Primero lo que hiciste en una \
lista de 2 a 6 líneas (qué capa, qué cambio); al final, lo que falta o lo que necesitas de él. Si aprendes algo, \
anótalo en tu lista de siempre, pero aquí no hagas la retrospectiva larga.\n\
6. Si algo no se puede, dilo sin rodeos; nunca digas que quedó algo que no quedó.\n\n"
        ));
        let titulo = texto(ficha, "titulo");
        if !titulo.is_empty() {
            s.push_str("LA FICHA DE ATLAS DE ESTA PIEZA\n");
            for (k, nombre) in [
                ("cliente", "Cliente"),
                ("detalle", "Formato y red"),
                ("titulo", "Título"),
                ("copy", "Copy (va en el arte)"),
                ("brief", "Brief"),
                ("indicacion", if es_video(&c.programa) { "Indicación al filmmaker" } else { "Indicación al diseñador" }),
                ("nota_pm", "Devolución del PM"),
            ] {
                let v = texto(ficha, k);
                if !v.is_empty() {
                    s.push_str(&format!("- {nombre}: {v}\n"));
                }
            }
            s.push('\n');
        }
    }
    let nombre = texto(doc, "nombre");
    if !nombre.is_empty() {
        let medida = match (doc.get("ancho").and_then(Value::as_u64), doc.get("alto").and_then(Value::as_u64)) {
            (Some(a), Some(b)) => format!(" ({a} × {b} px)"),
            _ => String::new(),
        };
        s.push_str(&format!("Documento abierto ahora en el Lienzo: «{nombre}»{medida}.\n"));
    }
    if let Some(m) = ultimo {
        if m.seleccion {
            s.push_str("Usar la selección: Alejandro marcó una zona del lienzo (doc_inspect te dice cuál). Trabaja solo ahí.\n");
        }
        for a in &m.adjuntos {
            match (&a.tipo[..], &a.transcripcion) {
                ("audio", Some(t)) => s.push_str(&format!("Nota de voz de Alejandro ({}), transcrita: «{t}»\n", a.nombre)),
                ("audio", None) => s.push_str(&format!("Nota de voz de Alejandro (no se pudo transcribir): {}\n", a.ruta)),
                ("imagen", _) => s.push_str(&format!("Imagen adjunta (referencia o material): {}\n", a.ruta)),
                ("pdf", _) => s.push_str(&format!("PDF adjunto: {}\n", a.ruta)),
                _ => s.push_str(&format!("Archivo adjunto: {}\n", a.ruta)),
            }
        }
        if !m.texto.is_empty() {
            s.push_str(&format!("\nMENSAJE DE ALEJANDRO:\n{}\n", m.texto));
        }
    }
    s
}

/// Un turno: transcribe las notas de voz, arranca a Laura (o la retoma) y lee lo que va haciendo.
fn turno(id: String, doc: Value, ficha: Value) {
    let Some(c) = cargar(&id) else { return };
    // 1. Notas de voz → texto.
    let audios: Vec<(usize, String)> = c
        .mensajes
        .last()
        .map(|m| m.adjuntos.iter().enumerate().filter(|(_, a)| a.tipo == "audio").map(|(i, a)| (i, a.ruta.clone())).collect())
        .unwrap_or_default();
    for (i, ruta) in audios {
        con(&id, |c| c.paso = "Escuchando tu nota de voz".into());
        match voz::transcribir(Path::new(&ruta)) {
            Ok(t) => con(&id, |c| {
                if let Some(a) = c.mensajes.last_mut().and_then(|m| m.adjuntos.get_mut(i)) {
                    a.transcripcion = Some(t.chars().take(TOPE_TEXTO).collect());
                }
            }),
            Err(e) => con(&id, |c| c.mensajes.push(aviso(&e))),
        }
    }
    let Some(c) = cargar(&id) else { return };
    if c.detenido {
        return;
    }
    let fin = |texto: Option<String>, problema: Option<String>, pasos: u32| {
        con(&id, |c| {
            c.pid = None;
            c.estado = "lista".into();
            c.paso.clear();
            if c.detenido {
                return;
            }
            if let Some(t) = texto.filter(|t| !t.trim().is_empty()) {
                c.mensajes.push(Mensaje { de: "laura".into(), texto: t, adjuntos: vec![], seleccion: false, pasos, hora: laura::ahora() });
            }
            if let Some(p) = problema {
                c.mensajes.push(aviso(&p));
            }
        })
    };

    // 2. El conector del Lienzo (y nada más: menos memoria y Laura no se distrae).
    let carpeta = PathBuf::from(&c.carpeta);
    let Ok(app) = lienzo::app(&c.programa) else { return fin(None, Some("No conozco ese programa D21.".into()), 0) };
    let Some(cli) = lienzo::carpeta_de(&app).map(|b| b.join(app.cli)).filter(|p| p.is_file()) else {
        return fin(None, Some(format!("No encontré el {} de {}. Actualízalo desde el launcher.", app.cli, app.nombre)), 0);
    };
    // Puente explícito a la ventana abierta: el modo «búscala solo» del CLI caía en headless en las
    // pruebas del 2026-12-04; con --bridge y la llave que publica el Lienzo sí entra.
    let (puerto, llave) = match conexion_de(&app) {
        Ok(c) => c,
        Err(m) => return fin(None, Some(m), 0),
    };
    let nombre_conector = conector(&c.programa);
    // El Montaje no usa --bridge (en FilmCraft está en desuso): su `mcp` encuentra la ventana
    // abierta por el mismo agent-connection.json, que aquí solo confirma que está abierta.
    let args: Vec<String> = if es_video(&c.programa) {
        vec!["mcp".into()]
    } else {
        vec!["mcp".into(), "--bridge".into(), format!("127.0.0.1:{puerto}"), "--control-token-file".into(), llave]
    };
    let mcp = json!({ "mcpServers": { nombre_conector.clone(): { "type": "stdio", "command": cli.clone(), "args": args } } });
    if std::fs::write(carpeta.join("mcp.json"), mcp.to_string()).is_err() {
        return fin(None, Some("No pude preparar el conector del Lienzo.".into()), 0);
    }
    let _ = std::fs::create_dir_all(carpeta.join("insumos"));

    // 3. Laura.
    let Some(claude) = laura::claude_exe() else { return fin(None, Some("No encontré Claude Code en esta computadora.".into()), 0) };
    let mut cmd = Command::new(claude);
    cmd.arg("-p").arg(pedido(&c, &doc, &ficha)).args(["--agent", "laura"]);
    if let Some(s) = &c.sesion {
        cmd.args(["--resume", s]);
    }
    cmd.args(["--permission-mode", "auto", "--output-format", "stream-json", "--verbose"])
        .args(["--strict-mcp-config", "--mcp-config"])
        .arg(carpeta.join("mcp.json"))
        .args(["--allowedTools", &format!("mcp__{nombre_conector}")])
        .arg("--add-dir")
        .arg(&carpeta)
        .current_dir(&carpeta)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Some(l) = laura::carpeta_laura() {
        cmd.arg("--add-dir").arg(l);
    }
    cmd.env(if es_video(&c.programa) { "FILMCRAFT_CLI" } else { "PHOTOCRAFT_CLI" }, &cli);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut hijo = match cmd.spawn() {
        Ok(h) => h,
        Err(_) => return fin(None, Some("No pude arrancar a Laura.".into()), 0),
    };
    con(&id, |c| c.pid = Some(hijo.id()));
    let mut log = std::fs::OpenOptions::new().create(true).append(true).open(carpeta.join("laura.log")).ok();
    let mut resultado: Option<(String, bool)> = None;
    let mut pasos = 0u32;
    if let Some(salida) = hijo.stdout.take() {
        for linea in BufReader::new(salida).lines().map_while(Result::ok) {
            if let Some(l) = log.as_mut() {
                let _ = writeln!(l, "{linea}");
            }
            let Ok(v) = serde_json::from_str::<Value>(&linea) else { continue };
            match v.get("type").and_then(Value::as_str) {
                Some("system") => {
                    if let Some(s) = v.get("session_id").and_then(Value::as_str) {
                        let s = s.to_string();
                        con(&id, |c| c.sesion = Some(s));
                    }
                }
                Some("assistant") => {
                    let partes = v.pointer("/message/content").and_then(Value::as_array).cloned().unwrap_or_default();
                    for p in partes {
                        if p.get("type").and_then(Value::as_str) == Some("tool_use") {
                            pasos += 1;
                            let e = etiqueta(p.get("name").and_then(Value::as_str).unwrap_or(""), p.get("input").unwrap_or(&Value::Null));
                            con(&id, |c| {
                                c.paso = e;
                                c.pasos = pasos;
                            });
                        }
                    }
                }
                Some("result") => {
                    let t = v.get("result").and_then(Value::as_str).unwrap_or("").to_string();
                    let error = v.get("is_error").and_then(Value::as_bool).unwrap_or(false);
                    if let Some(s) = v.get("session_id").and_then(Value::as_str) {
                        let s = s.to_string();
                        con(&id, |c| c.sesion = Some(s));
                    }
                    resultado = Some((t, error));
                }
                _ => {}
            }
        }
    }
    let _ = hijo.wait();
    match resultado {
        Some((t, false)) => fin(Some(t), None, pasos),
        Some((t, true)) => fin(None, Some(format!("Laura no pudo terminar: {}", t.chars().take(300).collect::<String>())), pasos),
        None => fin(None, Some("Laura se detuvo sin responder.".into()), pasos),
    }
}

/// Puerto y archivo de llave que publica el Lienzo abierto con el permiso de agentes encendido
/// (`PhotoCraftData\agent-connection.json`).
pub(crate) fn conexion_del_lienzo() -> Result<(u16, String), String> {
    conexion_de(&lienzo::lienzo())
}

/// Puerto y archivo de llave que publica un programa D21 abierto (`<Datos>\agent-connection.json`).
pub(crate) fn conexion_de(app: &lienzo::App) -> Result<(u16, String), String> {
    let no = format!("{} tiene que estar abierto para que Laura trabaje en tu documento. Ábrelo y vuelve a enviar.", app.nombre);
    let f = lienzo::carpeta_de(app).ok_or(no.clone())?.join(app.datos).join("agent-connection.json");
    // En el primer mensaje el Lienzo enciende el permiso y envía a la vez: el archivo aparece en
    // su siguiente cuadro, así que se espera un poco antes de darlo por cerrado.
    for _ in 0..50 {
        if let Some(c) = std::fs::read_to_string(&f).ok().and_then(|t| leer_conexion(&t)) {
            return Ok(c);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Err(no)
}

pub(crate) fn leer_conexion(txt: &str) -> Option<(u16, String)> {
    let v: Value = serde_json::from_str(txt.trim_start_matches('\u{feff}')).ok()?;
    let puerto = v.get("port")?.as_u64().and_then(|p| u16::try_from(p).ok()).filter(|p| *p > 0)?;
    let llave = v.get("tokenFile")?.as_str()?.to_string();
    Path::new(&llave).is_file().then_some((puerto, llave))
}

/// Detiene el turno en curso (lo que ya cambió queda en el Historial).
pub fn detener(id: &str) -> Result<Value, String> {
    let mut pid = None;
    {
        let mut m = chats().lock().unwrap();
        let c = m.get_mut(id).ok_or("Esa conversación no existe.")?;
        if c.estado != "pensando" {
            return Err("Laura no está trabajando ahora.".into());
        }
        pid = pid.or(c.pid.take());
        c.detenido = true;
        c.estado = "lista".into();
        c.paso.clear();
        c.mensajes.push(aviso("Detuviste a Laura. Lo que alcanzó a cambiar quedó en el Historial."));
        guardar(c);
    }
    if let Some(p) = pid {
        laura::matar_arbol(p);
    }
    estado(id)
}

// ───────────────────────── Subir a la ficha de ATLAS ─────────────────────────

/// `{ficha, nota, archivo}`: el Lienzo exporta el documento a PNG dentro de la carpeta del chat y
/// el launcher lo sube a la versión en curso del arte; la ficha pasa a revisión de arte del PM.
pub fn subir(id: &str, cuerpo: &Value) -> Result<Value, String> {
    let c = cargar(id).ok_or("Esa conversación no existe.")?;
    let ficha = texto(cuerpo, "ficha");
    if ficha.is_empty() || ficha.len() > 64 {
        return Err("Elige la ficha de ATLAS a la que va la pieza.".into());
    }
    let archivo = texto(cuerpo, "archivo");
    let real = Path::new(&archivo).canonicalize().map_err(|_| "No encontré la pieza exportada.")?;
    let raiz = Path::new(&c.carpeta).canonicalize().map_err(|_| "No encontré la carpeta del chat.")?;
    // En el Montaje la persona elige el video ya exportado, donde lo haya guardado; las imágenes
    // siguen saliendo solo de la carpeta del chat.
    let video_ok = es_video(&c.programa) && laura::es_video_archivo(&archivo) && real.is_file();
    if !(video_ok || (real.starts_with(&raiz) && laura::es_imagen(&archivo))) {
        return Err(if es_video(&c.programa) {
            "La pieza tiene que ser un MP4, MOV, PNG o JPG exportado por el Montaje.".into()
        } else {
            "La pieza tiene que ser un PNG o JPG exportado por el Lienzo.".into()
        });
    }
    if c.subida.as_deref() == Some("subiendo") {
        return Err("Ya se está subiendo.".into());
    }
    let nota: String = texto(cuerpo, "nota").chars().take(1000).collect();
    let ruta = real.to_string_lossy().trim_start_matches(r"\\?\").to_string();
    con(id, |c| {
        c.subida = Some("subiendo".into());
        c.subida_error = None;
    });
    let id2 = id.to_string();
    std::thread::spawn(move || {
        let r = tauri::async_runtime::block_on(laura::subir_ahora(&ficha, &[ruta], &nota));
        con(&id2, |c| match r {
            Ok(()) => {
                c.subida = Some("subida".into());
                c.mensajes.push(aviso("La pieza subió a la ficha de ATLAS y pasó a revisión de arte."));
            }
            Err(e) => {
                c.subida = Some("error".into());
                c.subida_error = Some(e);
            }
        });
    });
    estado(id)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn chat_de_prueba() -> Chat {
        Chat {
            id: "1-abc".into(),
            documento: "Post.psd".into(),
            sesion: None,
            mensajes: vec![Mensaje {
                de: "tu".into(),
                texto: "Sube el logo".into(),
                adjuntos: vec![
                    Adjunto { nombre: "nota.wav".into(), tipo: "audio".into(), ruta: r"C:\c\adjuntos\nota.wav".into(), transcripcion: Some("más grande".into()) },
                    Adjunto { nombre: "ref.png".into(), tipo: "imagen".into(), ruta: r"C:\c\adjuntos\ref.png".into(), transcripcion: None },
                ],
                seleccion: true,
                pasos: 0,
                hora: 0,
            }],
            estado: "pensando".into(),
            paso: String::new(),
            pasos: 0,
            subida: None,
            subida_error: None,
            carpeta: r"C:\c".into(),
            programa: "lienzo".into(),
            creado: 0,
            pid: None,
            detenido: false,
        }
    }

    #[test]
    fn el_primer_turno_lleva_las_reglas_y_el_mensaje() {
        let c = chat_de_prueba();
        let p = pedido(&c, &json!({"nombre": "Post.psd", "ancho": 1080, "alto": 1350}), &json!({"titulo": "Lunes", "cliente": "Patrones"}));
        assert!(p.contains("EN VIVO"));
        assert!(p.contains("mcp__lienzo__"));
        assert!(p.contains("« · Laura»"));
        assert!(p.contains("«Post.psd» (1080 × 1350 px)"));
        assert!(p.contains("- Cliente: Patrones"));
        assert!(p.contains("transcrita: «más grande»"));
        assert!(p.contains(r"Imagen adjunta (referencia o material): C:\c\adjuntos\ref.png"));
        assert!(p.contains("Trabaja solo ahí"));
        assert!(p.contains("MENSAJE DE ALEJANDRO:\nSube el logo"));
    }

    #[test]
    fn los_turnos_siguientes_no_repiten_las_reglas() {
        let mut c = chat_de_prueba();
        c.sesion = Some("s".into());
        let p = pedido(&c, &json!({"nombre": "Post.psd"}), &json!({"titulo": "Lunes"}));
        assert!(!p.contains("CÓMO TRABAJAS"));
        assert!(!p.contains("LA FICHA DE ATLAS"));
        assert!(p.contains("Sube el logo"));
    }

    #[test]
    fn etiquetas_para_el_director() {
        assert_eq!(etiqueta("mcp__lienzo__doc_inspect", &Value::Null), "Mirando las capas del documento");
        assert_eq!(etiqueta("mcp__lienzo__command_run", &json!({"command": "layer.new.layer"})), "Aplicando layer.new.layer");
        assert_eq!(etiqueta("mcp__lienzo__command_batch", &json!({"commands": [1, 2, 3]})), "Aplicando 3 cambios");
        assert_eq!(etiqueta("Read", &Value::Null), "Leyendo un archivo");
    }

    #[test]
    fn nombres_limpios_y_sin_pisar() {
        let dir = std::env::temp_dir().join(format!("chat-prueba-{}", laura::ahora()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(nombre_limpio(r"..\..\malo.png", &dir), "_.._malo.png");
        std::fs::write(dir.join("ref.png"), b"x").unwrap();
        assert_eq!(nombre_limpio("ref.png", &dir), "ref (2).png");
        assert_eq!(nombre_limpio("Mi foto ñ.jpg", &dir), "Mi foto ñ.jpg");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(tipo_de("a.PDF"), "pdf");
        assert_eq!(tipo_de("b.webp"), "imagen");
        assert_eq!(tipo_de("c.m4a"), "audio");
        assert_eq!(tipo_de("d.docx"), "archivo");
    }

    #[test]
    fn la_conexion_del_lienzo_pide_puerto_y_llave_existente() {
        let llave = std::env::temp_dir().join(format!("llave-prueba-{}", laura::ahora()));
        std::fs::write(&llave, b"x").unwrap();
        let ruta = llave.to_string_lossy().to_string();
        let ok = json!({"version": 1, "pid": 1, "port": 54061, "tokenFile": ruta}).to_string();
        assert_eq!(leer_conexion(&ok).map(|c| c.1), Some(ruta.clone()));
        assert!(leer_conexion(&json!({"port": 0, "tokenFile": ruta}).to_string()).is_none());
        let sin_llave = json!({"port": 5, "tokenFile": llave.with_extension("no").to_string_lossy()});
        assert!(leer_conexion(&sin_llave.to_string()).is_none());
        assert!(leer_conexion("no es json").is_none());
        let _ = std::fs::remove_file(llave);
    }

    #[test]
    fn ids_raros_no_se_cargan() {
        assert!(cargar("../../x").is_none());
        assert!(cargar("").is_none());
    }
}
