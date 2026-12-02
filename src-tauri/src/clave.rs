//! LA CLAVE PERSONAL de esta computadora (la que entrega ATLAS al aprobar la conexión).
//!
//! Vive en el Administrador de credenciales de Windows, protegida con el usuario de Windows, y
//! solo la toca la parte nativa del programa: la página de la isla nunca la ve.

use keyring::Entry;

const SERVICIO: &str = "ATLAS para Windows";
const CUENTA: &str = "isla";

fn entrada() -> Option<Entry> {
    Entry::new(SERVICIO, CUENTA).ok()
}

pub fn leer() -> Option<String> {
    entrada()?.get_password().ok().filter(|c| !c.is_empty())
}

pub fn guardar(clave: &str) -> Result<(), String> {
    entrada()
        .ok_or_else(|| "No se pudo abrir el almacén de credenciales de Windows.".to_string())?
        .set_password(clave)
        .map_err(|e| format!("No se pudo guardar la clave: {e}"))
}

pub fn borrar() {
    if let Some(e) = entrada() {
        let _ = e.delete_credential();
    }
}
