//! LAURA EN EL D21 LIENZO (Fase 4 de `docs/plan-laura-photocraft.html` en ATLAS).
//!
//! El D21 Lienzo le pasa al launcher, por el canal privado, las fichas que eligió el Director.
//! Cada ficha es un trabajo: el launcher arranca a Laura (Claude Code con el agente `laura`, sin
//! ventana) en una carpeta propia y le da el `photocraft-cli` del D21 Lienzo para armar la pieza
//! por capas. Hasta `max` a la vez (1 a 5, arranca en 3; se elige en el panel); el resto espera.
//!
//! Desde 2026-12-18 también el D21 Montaje (FilmCraft): cada trabajo sabe de qué programa vino
//! (`programa`: el id de `lienzo::APPS`), cada panel ve solo los suyos, y en video Laura arma un
//! proyecto de FilmCraft (`proyecto`, .fcproj) y exporta el video en vez de un PSD.
//!
//! Carpeta de cada trabajo: `%LOCALAPPDATA%\D21\<Programa>\trabajos\<id>\`
//!   encargo.json   la ficha tal como llegó de ATLAS
//!   progreso.json  lo escribe Laura en cada paso: {"paso": "...", "porcentaje": 0-100}
//!   resultado.json lo escribe Laura al terminar: {"psd", "entregables": [...], "notas"}
//!   laura.log      lo que dijo Claude Code (para entender un error)
//!
//! «Subir a la ficha de ATLAS» lo pide el Director pieza por pieza: los entregables (PNG/JPG) van a
//! la versión en curso del arte en Drive y la ficha pasa a revisión de arte del PM.

use crate::{api, lienzo, referencias};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const MAX_TOPE: usize = 5;
static MAX: AtomicUsize = AtomicUsize::new(3);

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Estado {
    EnCola,
    Trabajando,
    Lista,
    Error,
    Cancelada,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Trabajo {
    pub id: String,
    pub ficha: String,
    pub titulo: String,
    pub cliente: String,
    pub estado: Estado,
    pub paso: String,
    pub porcentaje: u8,
    pub carpeta: String,
    /// De qué programa D21 vino («lienzo», «filmcraft»…). Los trabajos viejos son del Lienzo.
    #[serde(default = "del_lienzo")]
    pub programa: String,
    #[serde(default)]
    pub psd: Option<String>,
    /// El proyecto de FilmCraft que dejó Laura (D21 Montaje).
    #[serde(default)]
    pub proyecto: Option<String>,
    #[serde(default)]
    pub entregables: Vec<String>,
    #[serde(default)]
    pub notas: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
    /// null · "subiendo" · "subida" · "error"
    #[serde(default)]
    pub subida: Option<String>,
    #[serde(default)]
    pub subida_error: Option<String>,
    pub creado: u64,
    #[serde(skip)]
    pid: Option<u32>,
    #[serde(skip)]
    encargo: Value,
}

fn del_lienzo() -> String {
    "lienzo".into()
}

fn es_video(programa: &str) -> bool {
    programa == "filmcraft"
}

fn lista() -> &'static Mutex<Vec<Trabajo>> {
    static L: OnceLock<Mutex<Vec<Trabajo>>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(cargar()))
}

pub(crate) fn ahora() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub(crate) fn base() -> Option<PathBuf> {
    let l = std::env::var("LOCALAPPDATA").ok()?;
    Some(PathBuf::from(l).join("D21").join("Lienzo"))
}

fn carpeta_trabajos() -> Option<PathBuf> {
    base().map(|b| b.join("trabajos"))
}

// ───────────────────────── Guardar la lista (sobrevive a cerrar el launcher) ─────────────────────────

fn cargar() -> Vec<Trabajo> {
    let Some(f) = carpeta_trabajos().map(|c| c.join("trabajos.json")) else { return vec![] };
    let Ok(t) = std::fs::read_to_string(f) else { return vec![] };
    let mut v: Vec<Trabajo> = serde_json::from_str(&t).unwrap_or_default();
    for t in v.iter_mut() {
        if matches!(t.estado, Estado::EnCola | Estado::Trabajando) {
            // El launcher se cerró a mitad: si Laura alcanzó a terminar, vale; si no, se marca.
            if !leer_resultado(t) {
                t.estado = Estado::Error;
                t.error = Some("Se cerró el D21 Launcher antes de que Laura terminara.".into());
            }
        }
        if t.subida.as_deref() == Some("subiendo") {
            t.subida = Some("error".into());
            t.subida_error = Some("Se cerró el D21 Launcher a mitad de la subida.".into());
        }
    }
    v
}

fn guardar(v: &[Trabajo]) {
    let Some(c) = carpeta_trabajos() else { return };
    let _ = std::fs::create_dir_all(&c);
    if let Ok(t) = serde_json::to_string(v) {
        let _ = std::fs::write(c.join("trabajos.json"), t);
    }
}

// ───────────────────────── Leer lo que escribe Laura ─────────────────────────

/// Lee progreso.json del trabajo (si Laura ya lo escribió).
fn leer_progreso(t: &mut Trabajo) {
    let f = Path::new(&t.carpeta).join("progreso.json");
    let Ok(txt) = std::fs::read_to_string(f) else { return };
    let Ok(v) = serde_json::from_str::<Value>(txt.trim_start_matches('\u{feff}')) else { return };
    if let Some(p) = v.get("paso").and_then(Value::as_str) {
        t.paso = p.chars().take(140).collect();
    }
    if let Some(n) = v.get("porcentaje").and_then(Value::as_f64) {
        t.porcentaje = n.clamp(0.0, 99.0) as u8;
    }
}

/// Dentro de la carpeta del trabajo y existente; si no, nada (Laura no puede apuntar afuera).
fn archivo_del_trabajo(carpeta: &str, nombre: &str) -> Option<String> {
    let c = Path::new(carpeta);
    let p = c.join(nombre);
    let real = p.canonicalize().ok()?;
    let raiz = c.canonicalize().ok()?;
    (real.starts_with(&raiz) && real.is_file()).then(|| real.to_string_lossy().trim_start_matches(r"\\?\").to_string())
}

/// Lee resultado.json: true si la pieza está (el PSD, o en video el proyecto de FilmCraft).
fn leer_resultado(t: &mut Trabajo) -> bool {
    let f = Path::new(&t.carpeta).join("resultado.json");
    let Ok(txt) = std::fs::read_to_string(f) else { return false };
    let Ok(v) = serde_json::from_str::<Value>(txt.trim_start_matches('\u{feff}')) else { return false };
    let video = es_video(&t.programa);
    let clave = if video { "proyecto" } else { "psd" };
    let Some(pieza) = v.get(clave).and_then(Value::as_str).and_then(|p| archivo_del_trabajo(&t.carpeta, p)) else {
        return false;
    };
    if video {
        t.proyecto = Some(pieza);
    } else {
        t.psd = Some(pieza);
    }
    let programa = t.programa.clone();
    t.entregables = v
        .get("entregables")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .filter(|n| es_entregable(&programa, n))
                .filter_map(|n| archivo_del_trabajo(&t.carpeta, n))
                .take(20)
                .collect()
        })
        .unwrap_or_default();
    t.notas = v.get("notas").and_then(Value::as_str).map(|s| s.chars().take(1200).collect());
    t.estado = Estado::Lista;
    t.porcentaje = 100;
    t.paso = "Lista".into();
    t.error = None;
    true
}

pub(crate) fn es_imagen(n: &str) -> bool {
    let n = n.to_ascii_lowercase();
    n.ends_with(".png") || n.ends_with(".jpg") || n.ends_with(".jpeg")
}

pub(crate) fn es_video_archivo(n: &str) -> bool {
    let n = n.to_ascii_lowercase();
    n.ends_with(".mp4") || n.ends_with(".mov")
}

/// Lo que se puede subir a la ficha: imágenes, y en video también el video exportado.
fn es_entregable(programa: &str, n: &str) -> bool {
    es_imagen(n) || (es_video(programa) && es_video_archivo(n))
}

pub(crate) fn mime_de(n: &str) -> &'static str {
    let n = n.to_ascii_lowercase();
    if n.ends_with(".png") {
        "image/png"
    } else if n.ends_with(".mp4") {
        "video/mp4"
    } else if n.ends_with(".mov") {
        "video/quicktime"
    } else {
        "image/jpeg"
    }
}

/// Lo último que dijo Claude Code (el evento `result` de stream-json), para explicar un error.
pub(crate) fn motivo_del_log(carpeta: &str) -> Option<String> {
    let txt = std::fs::read_to_string(Path::new(carpeta).join("laura.log")).ok()?;
    txt.lines().rev().find_map(|l| {
        let v: Value = serde_json::from_str(l).ok()?;
        (v.get("type")?.as_str()? == "result")
            .then(|| v.get("result").and_then(Value::as_str).unwrap_or("").chars().take(300).collect())
    })
}

// ───────────────────────── Encontrar Claude Code, el CLI del Lienzo y la carpeta de Laura ─────────────────────────

/// claude.exe: `D21_CLAUDE`, el instalador propio (`.local\bin`), el PATH o el que trae la extensión
/// del editor (la versión más nueva).
pub fn claude_exe() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("D21_CLAUDE").map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(p);
    }
    let perfil = PathBuf::from(std::env::var_os("USERPROFILE")?);
    let local = perfil.join(".local").join("bin").join("claude.exe");
    if local.is_file() {
        return Some(local);
    }
    if let Some(path) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&path) {
            let c = d.join("claude.exe");
            if c.is_file() {
                return Some(c);
            }
        }
    }
    let mut candidatas: Vec<(SystemTime, PathBuf)> = vec![];
    for editor in [".antigravity-ide", ".vscode", ".cursor", ".windsurf"] {
        let Ok(rd) = std::fs::read_dir(perfil.join(editor).join("extensions")) else { continue };
        for e in rd.flatten() {
            if !e.file_name().to_string_lossy().starts_with("anthropic.claude-code-") {
                continue;
            }
            let exe = e.path().join("resources").join("native-binary").join("claude.exe");
            if let Ok(m) = exe.metadata().and_then(|m| m.modified()) {
                candidatas.push((m, exe));
            }
        }
    }
    candidatas.into_iter().max_by_key(|(m, _)| *m).map(|(_, p)| p)
}

pub(crate) fn carpeta_laura() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("D21_LAURA_DIR").map(PathBuf::from).filter(|p| p.is_dir()) {
        return Some(p);
    }
    let p = PathBuf::from(std::env::var_os("USERPROFILE")?)
        .join("Desktop")
        .join("Claude")
        .join("cerebro claude")
        .join("LAURA");
    p.is_dir().then_some(p)
}

pub(crate) fn tiene_agente_laura() -> bool {
    std::env::var_os("USERPROFILE")
        .map(|u| PathBuf::from(u).join(".claude").join("agents").join("laura.md").is_file())
        .unwrap_or(false)
}

// ───────────────────────── El encargo para Laura ─────────────────────────

fn texto(f: &Value, k: &str) -> String {
    f.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string()
}

pub fn encargo(ficha: &Value, carpeta: &str, refs: &[referencias::ParaLaura], fuera: &[String]) -> String {
    encargo_de("lienzo", ficha, carpeta, refs, fuera)
}

pub fn encargo_de(programa: &str, ficha: &Value, carpeta: &str, refs: &[referencias::ParaLaura], fuera: &[String]) -> String {
    let video = es_video(programa);
    let nombre = lienzo::app(programa).map(|a| a.nombre).unwrap_or("D21 Lienzo");
    let mut s = String::new();
    s.push_str(&format!("Eres Laura. Este es un encargo del {nombre}: Alejandro eligió esta ficha de ATLAS en el panel y \
pulsó «Ejecutar con Laura». No está mirando este chat: trabajas sola, de principio a fin, sin hacerle preguntas.\n\n"));
    s.push_str("FICHA DE ATLAS\n");
    for (k, nombre) in [
        ("cliente", "Cliente"),
        ("detalle", "Formato y red"),
        ("titulo", "Título de la pieza"),
        ("entrega", "Entrega (fecha límite)"),
        ("copy", "Copy (el texto que va en el arte)"),
        ("caption", "Pie de publicación (no va en el arte)"),
        ("brief", "Brief"),
        ("indicacion", if video { "Indicación al filmmaker" } else { "Indicación al diseñador" }),
        ("nota_pm", "Devolución del PM (lo que hay que corregir)"),
    ] {
        let v = texto(ficha, k);
        if !v.is_empty() {
            s.push_str(&format!("- {nombre}: {v}\n"));
        }
    }
    if let Some(n) = ficha.get("vuelta").and_then(Value::as_u64).filter(|n| *n > 0) {
        s.push_str(&format!("- Vuelta de arte: {n}\n"));
    }
    let marca = texto(ficha, "marca");
    if !marca.is_empty() {
        // El Lienzo manda la dirección completa; si llega solo el id de la carpeta, se arma.
        let url = if marca.starts_with("https://") { marca } else { format!("https://drive.google.com/drive/folders/{marca}") };
        s.push_str(&format!("- Carpeta «01 Marca» del cliente en Drive: {url}\n"));
    }
    if !refs.is_empty() || !fuera.is_empty() {
        s.push_str("\nREFERENCIAS DE LA FICHA (de ATLAS)\n");
        for r in refs {
            s.push_str(&format!("- {} · {} → ya está en {}\n", r.nombre, referencias::origen_legible(&r.origen), r.archivo));
        }
        for f in fuera {
            s.push_str(&format!("- {f}\n"));
        }
        s.push_str(if video {
            "Mira cada referencia ANTES de editar: lo que subió el equipo y lo adjuntado en la revisión son material \
de trabajo (las tomas, el estilo o la estructura a seguir); el ejemplo de IA solo orienta la idea.\n"
        } else {
            "Mira cada imagen ANTES de diseñar: lo que subió el equipo y lo adjuntado en la revisión son material \
de trabajo (producto real, estructura o estilo a seguir); el ejemplo de IA solo orienta la idea.\n"
        });
    }
    if video {
        s.push_str(&format!(
            "\nCARPETA DE ESTE TRABAJO: {carpeta}\nTodo lo que hagas (scripts, insumos, proyecto, video, notas) va aquí. \
El encargo completo está en encargo.json.\n\n"
        ));
        s.push_str(ENCARGO_VIDEO);
        return s;
    }
    s.push_str(&format!(
        "\nCARPETA DE ESTE TRABAJO: {carpeta}\nTodo lo que hagas (script, insumos, PSD, PNG, notas) va aquí. \
El encargo completo está en encargo.json.\n\n"
    ));
    s.push_str("CÓMO SE TRABAJA EN ESTE MODO\n\
1. Sigue tu proceso y tu doctrina como siempre: lee la ficha de marca del cliente en tu carpeta marcas/ \
(si no existe, la de Drive) y lo que tu README marca para este tipo de pieza. Si falta material (logo, fotos), \
usa lo que haya; si no hay, sigue con un marcador de posición declarado y dilo en las notas.\n\
   Si el brief o la indicación traen enlaces (Pinterest, una web, Drive), bájalos también a referencia/ y míralos. \
En las notas di qué referencias usaste y cuáles no (y por qué: licencia, no se pudo bajar…).\n\
2. PhotoCraft: usa el del D21 Lienzo. La variable PHOTOCRAFT_CLI ya apunta a su photocraft-cli.exe y tu \
herramientas/pc.py la respeta. NO abras ventanas de PhotoCraft (nada de photocraft.exe): el D21 Lienzo abre \
la pieza solo cuando termines.\n\
3. Progreso: al empezar cada paso escribe progreso.json en la carpeta del trabajo, así: \
{\"paso\": \"<qué estás haciendo, corto y en español>\", \"porcentaje\": <0 a 100>}. Alejandro lo ve en la barra.\n\
4. Al terminar guarda pieza.psd (por capas, editable) y los PNG finales al tamaño de publicación \
(carrusel: uno por lámina, 01.png, 02.png…). Después escribe resultado.json: \
{\"psd\": \"pieza.psd\", \"entregables\": [\"pieza.png\"], \"notas\": \"<3 a 6 líneas: qué hiciste y qué queda pendiente>\"}. \
resultado.json es lo último que escribes: es la señal de que terminaste.\n\
5. No subes nada a ATLAS ni le envías nada a nadie: Alejandro revisa la pieza y la sube desde el Lienzo.\n\
6. Cierra con tu retrospectiva corta, como siempre.\n");
    s
}

/// Cómo se trabaja un encargo del D21 Montaje (video).
const ENCARGO_VIDEO: &str = "CÓMO SE TRABAJA EN ESTE MODO (VIDEO)\n\
1. Sigue tu proceso de edición de reels como siempre: lee la ficha de marca del cliente en tu carpeta marcas/ \
(si no existe, la de Drive), tu MANUAL_FILMCRAFT.md y, si el cliente tiene una receta aprobada de \
reingenieria-reel, aplícala. El material crudo (tomas, audio) viene en las referencias y en la carpeta de \
material de la ficha: si no hay tomas con qué editar, no inventes el video; deja el proyecto con lo que haya \
(textos, estructura, música) y dilo claro en las notas.\n\
2. FilmCraft: usa el del D21 Montaje. La variable FILMCRAFT_CLI ya apunta a su filmcraft-cli.exe y tu \
herramientas/video/fc.py la respeta. NO abras ventanas de FilmCraft (nada de filmcraft.exe): el D21 Montaje abre \
el proyecto solo cuando termines.\n\
3. Progreso: al empezar cada paso escribe progreso.json en la carpeta del trabajo, así: \
{\"paso\": \"<qué estás haciendo, corto y en español>\", \"porcentaje\": <0 a 100>}. Alejandro lo ve en la barra.\n\
4. Al terminar guarda montaje.fcproj (el proyecto editable) y exporta el video final como pieza.mp4 \
(h264, audio a -14 LUFS, el formato que pida la ficha; vertical 1080x1920 si no dice). Si hace falta portada, \
guárdala como portada.png. Después escribe resultado.json: \
{\"proyecto\": \"montaje.fcproj\", \"entregables\": [\"pieza.mp4\"], \"notas\": \"<3 a 6 líneas: qué hiciste y qué queda pendiente>\"}. \
resultado.json es lo último que escribes: es la señal de que terminaste.\n\
5. No subes nada a ATLAS ni le envías nada a nadie: Alejandro revisa el video y lo sube desde el D21 Montaje.\n\
6. Cierra con tu retrospectiva corta, como siempre.\n";

// ───────────────────────── La cola ─────────────────────────

fn id_nuevo(ficha: &str) -> String {
    let corto: String = ficha.chars().filter(|c| c.is_ascii_alphanumeric()).take(8).collect();
    let mut b = [0u8; 3];
    let _ = getrandom::getrandom(&mut b);
    format!("{}-{}-{:02x}{:02x}{:02x}", ahora(), corto, b[0], b[1], b[2])
}

/// Lo que ve el Lienzo: el máximo y los trabajos con su progreso al día.
pub fn estado() -> Value {
    estado_de("lienzo")
}

/// Lo que ve un programa D21: el máximo y SUS trabajos con su progreso al día.
pub fn estado_de(programa: &str) -> Value {
    let mut v = lista().lock().unwrap();
    for t in v.iter_mut().filter(|t| t.estado == Estado::Trabajando) {
        leer_progreso(t);
    }
    let suyos: Vec<&Trabajo> = v.iter().filter(|t| t.programa == programa).collect();
    json!({
        "max": MAX.load(Ordering::Relaxed),
        "listo_para_laura": claude_exe().is_some() && tiene_agente_laura(),
        "trabajos": suyos,
    })
}

pub fn fijar_max(n: usize) {
    MAX.store(n.clamp(1, MAX_TOPE), Ordering::Relaxed);
    repartir();
}

/// Pone en cola las fichas. Una ficha que ya está en cola o trabajando no se repite.
pub fn encolar(fichas: &[Value]) -> Result<usize, String> {
    encolar_de("lienzo", fichas)
}

pub fn encolar_de(programa: &str, fichas: &[Value]) -> Result<usize, String> {
    let app = lienzo::app(programa)?;
    if claude_exe().is_none() {
        return Err("No encontré Claude Code en esta computadora.".into());
    }
    if !tiene_agente_laura() {
        return Err("Laura no está instalada en esta computadora.".into());
    }
    let raiz = lienzo::carpeta_de(&app).map(|c| c.join("trabajos")).ok_or_else(|| format!("No encontré la carpeta del {}.", app.nombre))?;
    let mut n = 0;
    {
        let mut v = lista().lock().unwrap();
        for f in fichas.iter().take(50) {
            let ficha = texto(f, "id");
            if ficha.is_empty() || ficha.len() > 64 {
                continue;
            }
            if v.iter().any(|t| t.ficha == ficha && t.programa == programa && matches!(t.estado, Estado::EnCola | Estado::Trabajando)) {
                continue;
            }
            let id = id_nuevo(&ficha);
            let carpeta = raiz.join(&id);
            std::fs::create_dir_all(&carpeta).map_err(|_| "No pude crear la carpeta del trabajo.")?;
            let _ = std::fs::write(carpeta.join("encargo.json"), serde_json::to_string_pretty(f).unwrap_or_default());
            v.push(Trabajo {
                id,
                ficha,
                titulo: texto(f, "titulo").chars().take(200).collect(),
                cliente: texto(f, "cliente").chars().take(120).collect(),
                estado: Estado::EnCola,
                paso: "En espera".into(),
                porcentaje: 0,
                carpeta: carpeta.to_string_lossy().to_string(),
                programa: programa.to_string(),
                psd: None,
                proyecto: None,
                entregables: vec![],
                notas: None,
                error: None,
                subida: None,
                subida_error: None,
                creado: ahora(),
                pid: None,
                encargo: f.clone(),
            });
            n += 1;
        }
        guardar(&v);
    }
    repartir();
    Ok(n)
}

/// Arranca los que esperan mientras haya lugar.
fn repartir() {
    let max = MAX.load(Ordering::Relaxed);
    let mut arrancar = vec![];
    {
        let mut v = lista().lock().unwrap();
        let mut activos = v.iter().filter(|t| t.estado == Estado::Trabajando).count();
        for t in v.iter_mut() {
            if activos >= max {
                break;
            }
            if t.estado == Estado::EnCola {
                t.estado = Estado::Trabajando;
                t.paso = "Leyendo la ficha y la marca".into();
                t.porcentaje = 2;
                activos += 1;
                arrancar.push((t.id.clone(), t.carpeta.clone(), t.encargo.clone(), t.programa.clone()));
            }
        }
        guardar(&v);
    }
    for (id, carpeta, ficha, programa) in arrancar {
        std::thread::spawn(move || correr(id, carpeta, ficha, programa));
    }
}

fn con<F: FnOnce(&mut Trabajo)>(id: &str, f: F) {
    let mut v = lista().lock().unwrap();
    if let Some(t) = v.iter_mut().find(|t| t.id == id) {
        f(t);
    }
    guardar(&v);
}

/// Un trabajo, de punta a punta: arranca a Laura, espera y lee el resultado.
fn correr(id: String, carpeta: String, ficha: Value, programa: String) {
    let fallo = |m: String| {
        con(&id, |t| {
            if t.estado != Estado::Cancelada {
                t.estado = Estado::Error;
                t.error = Some(m);
            }
        })
    };
    let Some(claude) = claude_exe() else { return fallo("No encontré Claude Code en esta computadora.".into()) };
    let Ok(log) = std::fs::File::create(Path::new(&carpeta).join("laura.log")) else {
        return fallo("No pude escribir en la carpeta del trabajo.".into());
    };
    // Las referencias de la ficha, bajadas antes de que Laura empiece (nunca frena el trabajo).
    con(&id, |t| t.paso = "Bajando las referencias de la ficha".into());
    let (refs, fuera) = referencias::para_laura(&ficha, Path::new(&carpeta));
    let mut cmd = Command::new(claude);
    cmd.arg("-p")
        .arg(encargo_de(&programa, &ficha, &carpeta, &refs, &fuera))
        .args(["--agent", "laura", "--permission-mode", "auto", "--output-format", "stream-json", "--verbose"])
        .arg("--add-dir")
        .arg(&carpeta)
        .current_dir(&carpeta)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log.try_clone().expect("log")))
        .stderr(Stdio::from(log));
    if let Some(l) = carpeta_laura() {
        cmd.arg("--add-dir").arg(l);
    }
    // El motor del programa D21 que pidió el trabajo (photocraft-cli del Lienzo, filmcraft-cli del Montaje).
    if let Ok(app) = lienzo::app(&programa) {
        if let Some(b) = lienzo::carpeta_de(&app) {
            let var = if es_video(&programa) { "FILMCRAFT_CLI" } else { "PHOTOCRAFT_CLI" };
            cmd.env(var, b.join(app.cli));
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut hijo = match cmd.spawn() {
        Ok(h) => h,
        Err(_) => return fallo("No pude arrancar a Laura.".into()),
    };
    con(&id, |t| t.pid = Some(hijo.id()));
    let salida = hijo.wait();
    con(&id, |t| {
        t.pid = None;
        if t.estado == Estado::Cancelada {
            return;
        }
        if leer_resultado(t) {
            return;
        }
        t.estado = Estado::Error;
        t.error = Some(match (&salida, motivo_del_log(&t.carpeta)) {
            (_, Some(m)) if !m.is_empty() => format!("Laura no terminó la pieza: {m}"),
            (Ok(s), _) if s.success() => "Laura terminó sin dejar la pieza (falta resultado.json).".into(),
            _ => "Laura se detuvo antes de terminar.".into(),
        });
    });
    repartir();
}

/// Detiene un trabajo (con todo lo que arrancó Laura: scripts y PhotoCraft sin ventana).
pub fn cancelar(id: &str) -> Result<(), String> {
    let mut pid = None;
    {
        let mut v = lista().lock().unwrap();
        let t = v.iter_mut().find(|t| t.id == id).ok_or("Ese trabajo no existe.")?;
        match t.estado {
            Estado::EnCola | Estado::Trabajando => {
                pid = t.pid.take();
                t.estado = Estado::Cancelada;
                t.paso = "Cancelada".into();
            }
            _ => return Err("Ese trabajo ya terminó.".into()),
        }
        guardar(&v);
    }
    if let Some(p) = pid {
        matar_arbol(p);
    }
    repartir();
    Ok(())
}

/// Mata un proceso con todo lo que arrancó (scripts, PhotoCraft sin ventana, el conector).
pub(crate) fn matar_arbol(pid: u32) {
    let mut k = Command::new("taskkill");
    k.args(["/PID", &pid.to_string(), "/T", "/F"]).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        k.creation_flags(0x0800_0000);
    }
    let _ = k.status();
}

/// Quita de la lista un trabajo terminado (la carpeta con la pieza se queda).
pub fn quitar(id: &str) -> Result<(), String> {
    let mut v = lista().lock().unwrap();
    let i = v.iter().position(|t| t.id == id).ok_or("Ese trabajo no existe.")?;
    if matches!(v[i].estado, Estado::EnCola | Estado::Trabajando) || v[i].subida.as_deref() == Some("subiendo") {
        return Err("Ese trabajo todavía está en curso.".into());
    }
    v.remove(i);
    guardar(&v);
    Ok(())
}

// ───────────────────────── Subir a la ficha de ATLAS ─────────────────────────

fn cliente_subida() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| {
        reqwest::Client::builder()
            // Una hora: un video con una conexión lenta tarda (antes 10 min, pensado para imágenes).
            .timeout(Duration::from_secs(3600))
            .build()
            .expect("cliente http")
    })
}

fn error_de(v: &Value) -> Option<String> {
    v.get("error").and_then(Value::as_str).map(str::to_string)
}

/// Sube los entregables a la versión en curso del arte y la envía al PM. Corre en su hilo.
pub fn subir(id: &str, nota: String) -> Result<(), String> {
    let (ficha, archivos) = {
        let mut v = lista().lock().unwrap();
        let t = v.iter_mut().find(|t| t.id == id).ok_or("Ese trabajo no existe.")?;
        if t.estado != Estado::Lista {
            return Err("La pieza todavía no está lista.".into());
        }
        match t.subida.as_deref() {
            Some("subiendo") => return Err("Ya se está subiendo.".into()),
            Some("subida") => return Err("Esta pieza ya se subió a la ficha.".into()),
            _ => {}
        }
        if t.entregables.is_empty() {
            return Err("Laura no dejó imágenes para subir.".into());
        }
        t.subida = Some("subiendo".into());
        t.subida_error = None;
        let r = (t.ficha.clone(), t.entregables.clone());
        guardar(&v);
        r
    };
    let id = id.to_string();
    let nota: String = nota.chars().take(1000).collect();
    std::thread::spawn(move || {
        let r = tauri::async_runtime::block_on(subir_ahora(&ficha, &archivos, &nota));
        con(&id, |t| match r {
            Ok(()) => t.subida = Some("subida".into()),
            Err(e) => {
                t.subida = Some("error".into());
                t.subida_error = Some(e);
            }
        });
    });
    Ok(())
}

pub(crate) async fn subir_ahora(ficha: &str, archivos: &[String], nota: &str) -> Result<(), String> {
    let explicar = |e: String| match e.as_str() {
        "desconectada" => "El D21 Launcher no está conectado a ATLAS.".to_string(),
        "sin_red" => "Sin conexión con ATLAS.".to_string(),
        _ => e,
    };
    for a in archivos {
        let ruta = Path::new(a);
        let nombre = ruta.file_name().and_then(|n| n.to_str()).unwrap_or("pieza.png").to_string();
        // Se sube leyendo del disco de a poco: un video no se carga entero en memoria.
        let tamano = std::fs::metadata(ruta).map_err(|_| format!("No pude leer {nombre}."))?.len();
        let r = api::pedido(
            reqwest::Method::POST,
            "/api/isla/fichas/arte",
            Some(json!({ "cardId": ficha, "nombre": nombre, "mime": mime_de(&nombre), "tamano": tamano })),
        )
        .await
        .map_err(explicar)?;
        if let Some(e) = error_de(&r) {
            return Err(e);
        }
        let url = r.get("url").and_then(Value::as_str).ok_or("ATLAS no dio dónde subir.")?;
        if !url.starts_with("https://www.googleapis.com/") {
            return Err("ATLAS dio una dirección de subida extraña.".into());
        }
        let archivo = tokio::fs::File::open(ruta).await.map_err(|_| format!("No pude leer {nombre}."))?;
        let put = cliente_subida()
            .put(url)
            .header("content-type", mime_de(&nombre))
            .header("content-length", tamano)
            .body(reqwest::Body::from(archivo))
            .send()
            .await
            .map_err(|_| format!("No se pudo subir {nombre} a Drive."))?;
        if !put.status().is_success() {
            return Err(format!("Drive rechazó {nombre} ({}).", put.status().as_u16()));
        }
    }
    let r = api::pedido(reqwest::Method::POST, "/api/isla/fichas/enviar", Some(json!({ "cardId": ficha, "nota": nota })))
        .await
        .map_err(explicar)?;
    match error_de(&r) {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Abre la carpeta del trabajo en el Explorador.
pub fn abrir_carpeta(id: &str) -> Result<(), String> {
    let carpeta = {
        let v = lista().lock().unwrap();
        v.iter().find(|t| t.id == id).map(|t| t.carpeta.clone()).ok_or("Ese trabajo no existe.")?
    };
    Command::new("explorer").arg(carpeta).spawn().map(|_| ()).map_err(|_| "No pude abrir la carpeta.".into())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_encargo_lleva_la_ficha_y_las_reglas() {
        let f = json!({
            "id": "abc", "titulo": "Lunes en Patrones", "cliente": "Patrones", "detalle": "Historia · Instagram",
            "copy": "Hoy toca", "nota_pm": "", "vuelta": 2, "marca": "XYZ"
        });
        let e = encargo(&f, r"C:\t\1", &[], &[]);
        assert!(e.contains("- Título de la pieza: Lunes en Patrones"));
        assert!(e.contains("- Copy (el texto que va en el arte): Hoy toca"));
        assert!(!e.contains("Devolución del PM"), "lo vacío no va");
        assert!(e.contains("Vuelta de arte: 2"));
        assert!(e.contains("drive/folders/XYZ"));
        assert!(e.contains(r"CARPETA DE ESTE TRABAJO: C:\t\1"));
        assert!(e.contains("resultado.json"));
        assert!(e.contains("NO abras ventanas"));
    }

    #[test]
    fn el_encargo_nombra_las_referencias_bajadas() {
        let f = json!({ "id": "abc", "titulo": "M-TRAC CUV", "cliente": "Neumáticos PR" });
        let refs = [referencias::ParaLaura { origen: "equipo".into(), nombre: "goma.png".into(), archivo: "referencia/01-goma.png".into() }];
        let fuera = ["«video.mp4» (material asignado a la pieza): no es una imagen, está en ATLAS.".to_string()];
        let e = encargo(&f, r"C:\t\1", &refs, &fuera);
        assert!(e.contains("REFERENCIAS DE LA FICHA"));
        assert!(e.contains("goma.png · subida por el equipo en la tarjeta → ya está en referencia/01-goma.png"));
        assert!(e.contains("video.mp4"));
        assert!(e.contains("Si el brief o la indicación traen enlaces"));
        let sin = encargo(&f, r"C:\t\1", &[], &[]);
        assert!(!sin.contains("REFERENCIAS DE LA FICHA"), "sin referencias no hay sección");
    }

    #[test]
    fn el_resultado_no_sale_de_su_carpeta() {
        let dir = std::env::temp_dir().join(format!("laura-prueba-{}", id_nuevo("x")));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("pieza.psd"), b"psd").unwrap();
        std::fs::write(dir.join("01.png"), b"png").unwrap();
        std::fs::write(
            dir.join("resultado.json"),
            r#"{"psd":"pieza.psd","entregables":["01.png","..\\afuera.png","nota.txt","no-existe.png"],"notas":"ok"}"#,
        )
        .unwrap();
        let mut t = Trabajo {
            id: "t".into(),
            ficha: "f".into(),
            titulo: String::new(),
            cliente: String::new(),
            estado: Estado::Trabajando,
            paso: String::new(),
            porcentaje: 0,
            carpeta: dir.to_string_lossy().to_string(),
            programa: "lienzo".into(),
            psd: None,
            proyecto: None,
            entregables: vec![],
            notas: None,
            error: None,
            subida: None,
            subida_error: None,
            creado: 0,
            pid: None,
            encargo: Value::Null,
        };
        std::fs::write(dir.join("progreso.json"), r#"{"paso":"Armando el fondo","porcentaje":140}"#).unwrap();
        leer_progreso(&mut t);
        assert_eq!(t.paso, "Armando el fondo");
        assert_eq!(t.porcentaje, 99, "nunca 100 antes de terminar");
        assert!(leer_resultado(&mut t));
        assert_eq!(t.estado, Estado::Lista);
        assert_eq!(t.entregables.len(), 1, "solo imágenes que existen dentro de la carpeta");
        assert!(t.entregables[0].ends_with("01.png"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
