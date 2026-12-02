# ATLAS para Windows

Programa de escritorio de D21 (paso 3 del plan `docs/plan-isla-escritorio.md` del repositorio de ATLAS).

- **Ventana de ATLAS**: la web de siempre, con ícono en el menú Inicio. Cerrarla la esconde; el programa sigue en la bandeja.
- **La isla**: la píldora de tareas y pendientes arriba en el centro de la pantalla (diseño D aprobado). Se esconde sola si hay algo a pantalla completa.
- **Ícono junto al reloj**: abrir ATLAS, silenciar (1 hora / hasta mañana), desconectar esta computadora, salir.
- Arranca con Windows (solo la isla), no se abre dos veces y se actualiza solo con versiones firmadas.

## Cómo se conecta

1. La isla pide un código a ATLAS (`/api/isla/codigo`).
2. Se abre `/isla/conectar` en la ventana de ATLAS; la persona inicia sesión y aprueba.
3. La isla canjea el código por su clave personal (`/api/isla/token`), que se guarda en el **Administrador de credenciales de Windows**.

Todo pedido a ATLAS lo hace la parte nativa (`src-tauri/src/api.rs`): la página de la isla nunca ve la clave. La ventana de ATLAS es una web sin permisos sobre la computadora (los comandos solo responden a la ventana `isla`).

## Estructura

- `ui/` — la isla (HTML, CSS y JS sin compilar).
- `src-tauri/` — el programa (Rust): ventanas, bandeja, conexión, pantalla completa, actualizador.
- `.github/workflows/instalador.yml` — compila en GitHub. Una etiqueta `v*` arma el instalador firmado como **borrador**; se publica a mano con el OK de Alejandro.

## Llave de las actualizaciones

La llave privada **no** está en el repositorio: vive en la computadora de Alejandro (`%USERPROFILE%\.tauri\atlas-isla.key`) y como secreto del repositorio (`TAURI_SIGNING_PRIVATE_KEY` y `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`). La pública está en `src-tauri/tauri.conf.json`. Si se pierde la privada, las computadoras instaladas no aceptarán actualizaciones nuevas.

## Pendiente (paso 4)

«Mi trabajo del día» sin conexión: copia local cifrada (DPAPI) de tareas y guiones, y cola de cambios con `/api/isla/sincronizar`.
