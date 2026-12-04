//! NOTAS DE VOZ PARA LAURA (Fase 5 de `docs/plan-laura-photocraft.html` en ATLAS).
//!
//! El D21 Lienzo pide «grabar» y «parar» por el canal privado; el launcher graba del micrófono
//! predeterminado y deja un WAV liviano (16 kHz, mono, 16 bits) en
//! `%LOCALAPPDATA%\D21\Lienzo\voz\`. El Lienzo lo adjunta al mensaje y el chat lo transcribe con
//! Groq (Whisper) antes de pasárselo a Laura. Decisión de Alejandro (2026-12-04): Groq en la nube,
//! no en la PC, porque la laptop no tiene memoria para transcribir.
//!
//! La llave de Groq vive en el Administrador de credenciales de Windows, como la de ATLAS. Para
//! ponerla sin pantalla nueva: se deja una vez en `%LOCALAPPDATA%\D21\Lienzo\groq.key`; el
//! launcher la pasa al Administrador de credenciales y borra el archivo.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use keyring::Entry;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Más de esto no se graba (Groq acepta hasta 25 MB; 5 minutos a 16 kHz son ~10 MB).
const TOPE_SEGUNDOS: u64 = 300;
const TASA: u32 = 16_000;

// ───────────────────────── La llave de Groq ─────────────────────────

fn entrada_groq() -> Option<Entry> {
    Entry::new("ATLAS para Windows", "groq").ok()
}

/// Si quedó la llave en `groq.key`, pasa al Administrador de credenciales y el archivo se borra.
pub fn migrar_llave() {
    let Some(f) = crate::laura::base().map(|b| b.join("groq.key")) else { return };
    let Ok(txt) = std::fs::read_to_string(&f) else { return };
    let llave = txt.trim().trim_start_matches("GROQ_API_KEY=").trim().to_string();
    if llave.len() < 20 {
        return;
    }
    if entrada_groq().is_some_and(|e| e.set_password(&llave).is_ok()) {
        let _ = std::fs::remove_file(f);
    }
}

fn llave_groq() -> Option<String> {
    entrada_groq()?.get_password().ok().filter(|c| !c.is_empty())
}

pub fn hay_llave() -> bool {
    llave_groq().is_some()
}

// ───────────────────────── Grabar ─────────────────────────

struct Grabacion {
    parar: mpsc::Sender<()>,
    hilo: std::thread::JoinHandle<Result<(Vec<f32>, u32), String>>,
    desde: Instant,
}

fn grabacion() -> &'static Mutex<Option<Grabacion>> {
    static G: OnceLock<Mutex<Option<Grabacion>>> = OnceLock::new();
    G.get_or_init(|| Mutex::new(None))
}

/// Lo que ve el Lienzo mientras graba.
pub fn estado() -> Value {
    let g = grabacion().lock().unwrap();
    match g.as_ref() {
        Some(gr) => json!({ "grabando": true, "segundos": gr.desde.elapsed().as_secs(), "tope": TOPE_SEGUNDOS }),
        None => json!({ "grabando": false, "llave": hay_llave() }),
    }
}

/// Mezcla los canales de un bloque en mono y lo suma a lo grabado (hasta el tope).
fn sumar(destino: &Mutex<Vec<f32>>, bloque: impl Iterator<Item = f32>, canales: usize, tope: usize) {
    let mut d = destino.lock().unwrap();
    if d.len() >= tope {
        return;
    }
    let mut acum = 0.0f32;
    let mut n = 0usize;
    for m in bloque {
        acum += m;
        n += 1;
        if n == canales {
            d.push(acum / canales as f32);
            acum = 0.0;
            n = 0;
        }
    }
    d.truncate(tope);
}

/// Arranca a grabar del micrófono predeterminado. La grabación vive en su propio hilo (el
/// `Stream` de cpal no puede cambiar de hilo) hasta que llegue «parar».
pub fn grabar() -> Result<Value, String> {
    let mut g = grabacion().lock().unwrap();
    if g.is_some() {
        return Err("Ya estoy grabando.".into());
    }
    let (tx, rx) = mpsc::channel::<()>();
    let (listo_tx, listo_rx) = mpsc::channel::<Result<(), String>>();
    let hilo = std::thread::spawn(move || -> Result<(Vec<f32>, u32), String> {
        let host = cpal::default_host();
        let fallo = |m: &str, listo: &mpsc::Sender<Result<(), String>>| -> Result<(Vec<f32>, u32), String> {
            let _ = listo.send(Err(m.to_string()));
            Err(m.to_string())
        };
        let Some(mic) = host.default_input_device() else {
            return fallo("No encontré un micrófono en esta computadora.", &listo_tx);
        };
        let Ok(conf) = mic.default_input_config() else {
            return fallo("No pude usar el micrófono (revisa el permiso de micrófono de Windows).", &listo_tx);
        };
        let tasa = conf.sample_rate().0;
        let canales = conf.channels().max(1) as usize;
        let tope = (tasa as u64 * TOPE_SEGUNDOS) as usize;
        let datos = Arc::new(Mutex::new(Vec::<f32>::with_capacity(tasa as usize * 30)));
        let error = |e: cpal::StreamError| eprintln!("micrófono: {e}");
        let d = datos.clone();
        let stream = match conf.sample_format() {
            cpal::SampleFormat::F32 => mic.build_input_stream(
                &conf.config(),
                move |b: &[f32], _: &_| sumar(&d, b.iter().copied(), canales, tope),
                error,
                None,
            ),
            cpal::SampleFormat::I16 => mic.build_input_stream(
                &conf.config(),
                move |b: &[i16], _: &_| sumar(&d, b.iter().map(|m| *m as f32 / 32768.0), canales, tope),
                error,
                None,
            ),
            cpal::SampleFormat::U16 => mic.build_input_stream(
                &conf.config(),
                move |b: &[u16], _: &_| sumar(&d, b.iter().map(|m| (*m as f32 - 32768.0) / 32768.0), canales, tope),
                error,
                None,
            ),
            _ => return fallo("El micrófono usa un formato que no sé leer.", &listo_tx),
        };
        let Ok(stream) = stream else {
            return fallo("No pude abrir el micrófono (¿lo está usando otro programa?).", &listo_tx);
        };
        if stream.play().is_err() {
            return fallo("No pude empezar a grabar.", &listo_tx);
        }
        let _ = listo_tx.send(Ok(()));
        // Hasta que pidan parar (o se corte el canal) y como mucho el tope, con margen.
        let _ = rx.recv_timeout(Duration::from_secs(TOPE_SEGUNDOS + 5));
        drop(stream);
        let v = std::mem::take(&mut *datos.lock().unwrap());
        Ok((v, tasa))
    });
    match listo_rx.recv_timeout(Duration::from_secs(10)) {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            let _ = hilo.join();
            return Err(e);
        }
        Err(_) => return Err("El micrófono no respondió.".into()),
    }
    *g = Some(Grabacion { parar: tx, hilo, desde: Instant::now() });
    Ok(json!({ "grabando": true, "segundos": 0, "tope": TOPE_SEGUNDOS }))
}

/// Para la grabación y deja el WAV. Devuelve `{ruta, segundos}`.
pub fn parar() -> Result<Value, String> {
    let gr = grabacion().lock().unwrap().take().ok_or("No estaba grabando.")?;
    let _ = gr.parar.send(());
    let (muestras, tasa) = gr.hilo.join().map_err(|_| "La grabación se cortó.".to_string())??;
    let mono = a_16k(&muestras, tasa);
    if mono.len() < (TASA as usize) / 2 {
        return Err("La nota quedó vacía (menos de medio segundo).".into());
    }
    let carpeta = crate::laura::base().ok_or("No encontré la carpeta del D21 Lienzo.")?.join("voz");
    std::fs::create_dir_all(&carpeta).map_err(|_| "No pude crear la carpeta de las notas de voz.")?;
    let ruta = carpeta.join(format!("nota-{}.wav", crate::laura::ahora()));
    std::fs::write(&ruta, wav(&mono, TASA)).map_err(|_| "No pude guardar la nota de voz.")?;
    Ok(json!({ "ruta": ruta.to_string_lossy(), "segundos": mono.len() as u64 / TASA as u64 }))
}

/// Descarta la grabación en curso.
pub fn cancelar() {
    if let Some(gr) = grabacion().lock().unwrap().take() {
        let _ = gr.parar.send(());
        let _ = gr.hilo.join();
    }
}

/// Pasa a 16 kHz: promedio por bloques si la tasa es múltiplo; si no, interpolación lineal.
pub(crate) fn a_16k(m: &[f32], tasa: u32) -> Vec<f32> {
    if tasa == TASA || m.is_empty() {
        return m.to_vec();
    }
    if tasa % TASA == 0 {
        let f = (tasa / TASA) as usize;
        return m.chunks(f).map(|c| c.iter().sum::<f32>() / c.len() as f32).collect();
    }
    let paso = tasa as f64 / TASA as f64;
    let n = (m.len() as f64 / paso) as usize;
    (0..n)
        .map(|i| {
            let x = i as f64 * paso;
            let a = x.floor() as usize;
            let b = (a + 1).min(m.len() - 1);
            let t = (x - a as f64) as f32;
            m[a] * (1.0 - t) + m[b] * t
        })
        .collect()
}

/// WAV PCM de 16 bits, mono.
pub(crate) fn wav(m: &[f32], tasa: u32) -> Vec<u8> {
    let datos = (m.len() * 2) as u32;
    let mut v = Vec::with_capacity(44 + datos as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + datos).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes()); // PCM
    v.extend_from_slice(&1u16.to_le_bytes()); // mono
    v.extend_from_slice(&tasa.to_le_bytes());
    v.extend_from_slice(&(tasa * 2).to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&datos.to_le_bytes());
    for s in m {
        v.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    v
}

// ───────────────────────── Transcribir (Groq) ─────────────────────────

pub(crate) fn es_audio(nombre: &str) -> bool {
    let n = nombre.to_ascii_lowercase();
    [".wav", ".mp3", ".m4a", ".ogg", ".opus", ".webm", ".flac", ".mp4", ".mpeg", ".mpga"].iter().any(|e| n.ends_with(e))
}

/// Transcribe un audio con Whisper en Groq (español). Corre bloqueando: va en el hilo del turno.
pub fn transcribir(ruta: &Path) -> Result<String, String> {
    let llave = llave_groq().ok_or("Falta la llave de Groq en el D21 Launcher para transcribir notas de voz.")?;
    let bytes = std::fs::read(ruta).map_err(|_| "No pude leer la nota de voz.")?;
    if bytes.len() > 24 * 1024 * 1024 {
        return Err("La nota de voz es muy larga para transcribirla (más de 24 MB).".into());
    }
    let nombre = ruta.file_name().and_then(|n| n.to_str()).unwrap_or("nota.wav").to_string();
    tauri::async_runtime::block_on(async move {
        let parte = reqwest::multipart::Part::bytes(bytes).file_name(nombre);
        let form = reqwest::multipart::Form::new()
            .part("file", parte)
            .text("model", "whisper-large-v3-turbo")
            .text("language", "es")
            .text("response_format", "text");
        let r = cliente()
            .post("https://api.groq.com/openai/v1/audio/transcriptions")
            .bearer_auth(llave)
            .multipart(form)
            .send()
            .await
            .map_err(|_| "Sin conexión con Groq para transcribir.".to_string())?;
        let estado = r.status();
        let texto = r.text().await.unwrap_or_default();
        if !estado.is_success() {
            return Err(match estado.as_u16() {
                401 => "Groq rechazó la llave (revísala en el D21 Launcher).".to_string(),
                429 => "Groq llegó a su límite por ahora; prueba en un rato.".to_string(),
                c => format!("Groq no pudo transcribir ({c})."),
            });
        }
        Ok(texto.trim().to_string())
    })
}

fn cliente() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| reqwest::Client::builder().timeout(Duration::from_secs(120)).build().expect("cliente http"))
}

/// La carpeta donde quedan las notas de voz (para que el chat pueda confiar en esas rutas).
pub(crate) fn carpeta() -> Option<PathBuf> {
    crate::laura::base().map(|b| b.join("voz"))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_wav_dice_lo_que_lleva() {
        let w = wav(&[0.0, 0.5, -0.5, 1.5], 16_000);
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(&w[8..16], b"WAVEfmt ");
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()), 8, "4 muestras de 2 bytes");
        assert_eq!(w.len(), 44 + 8);
        assert_eq!(i16::from_le_bytes([w[50], w[51]]), 32767, "lo que se pasa de 1 se recorta");
    }

    #[test]
    fn baja_a_16k_sin_cambiar_la_duracion() {
        let un_segundo_48k = vec![0.25f32; 48_000];
        let r = a_16k(&un_segundo_48k, 48_000);
        assert_eq!(r.len(), 16_000);
        assert!((r[100] - 0.25).abs() < 1e-6);
        let un_segundo_44k = vec![0.1f32; 44_100];
        let r = a_16k(&un_segundo_44k, 44_100);
        assert!((15_990..=16_000).contains(&r.len()), "{}", r.len());
    }

    #[test]
    fn reconoce_los_audios() {
        assert!(es_audio("Nota.WAV"));
        assert!(es_audio("audio.m4a"));
        assert!(!es_audio("ref.png"));
    }
}
