// LA ISLA DE ATLAS (D21 Launcher 0.2.0). Todo pedido a ATLAS pasa por la parte nativa (Rust): aquí
// solo se dibuja. La configuración (qué burbujas, qué avisos, horario, cada cuánto) la manda
// ATLAS en cada respuesta, según Parámetros › Isla de escritorio. Lo de cada persona (escondida o
// siempre visible, dónde vive) se guarda en esta computadora y lo comparte con el launcher.
(() => {
  const T = window.__TAURI__;
  const invoke = T.core.invoke;
  const ventana = T.window.getCurrentWindow();
  const el = document.getElementById("isla");
  const toastEl = document.getElementById("toast");

  const ICO = {
    tarea: '<svg viewBox="0 0 24 24"><path d="M9 11l3 3 8-8"/><path d="M20 12v6a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h9"/></svg>',
    agenda: '<svg viewBox="0 0 24 24"><rect x="3" y="5" width="18" height="16" rx="2"/><path d="M3 10h18M8 3v4M16 3v4"/></svg>',
    aprob: '<svg viewBox="0 0 24 24"><path d="M2 12s4-7 10-7 10 7 10 7-4 7-10 7-10-7-10-7z"/><circle cx="12" cy="12" r="3"/></svg>',
    contenido: '<svg viewBox="0 0 24 24"><rect x="3" y="3" width="18" height="18" rx="3"/><circle cx="9" cy="9" r="2"/><path d="M21 15l-5-5L5 21"/></svg>',
    atlas: '<svg viewBox="0 0 24 24"><path d="M12 3l8 18H4z"/></svg>',
    x: '<svg viewBox="0 0 24 24"><path d="M6 6l12 12M18 6L6 18"/></svg>',
    ir: '<svg viewBox="0 0 24 24"><path d="M7 17L17 7M8 7h9v9"/></svg>',
    chat: '<svg viewBox="0 0 24 24"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/></svg>',
  };
  const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const guardado = (k, d) => { try { return JSON.parse(localStorage.getItem(k)) ?? d; } catch { return d; } };
  const guardar = (k, v) => { try { localStorage.setItem(k, JSON.stringify(v)); } catch {} };

  // ── Estado ──
  const S = {
    conectada: false,
    estado: null,
    sinRed: false,
    actualizado: null,
    modo: "oculta", // oculta | reposo | alerta | abierta
    tab: "tareas",
    codigo: null,
    alertas: [],
    alertaActual: null,
    novedad: false, // algo nuevo sin mirar: se queda abajo brillando
    recientes: new Set(), // ids de aprobaciones nuevas (se resaltan en el panel)
    hechas: new Set(), // marcadas hechas, guardándose: se ven con ✓ y tachadas al instante
  };
  const preferencia = () => guardado("isla-modo", "oculta"); // oculta | visible
  let silencioHasta = guardado("silencioHasta", 0);
  let avisados = guardado("avisados", {});
  let temporizador = null;
  let esconderEn = null;
  // Fluidez (2026-12-04): el panel parpadeaba al cerrar una tarea porque cada repintado rehacía
  // todo con la animación de entrada. Ahora la entrada solo corre al cambiar de modo, un repintado
  // igual al anterior no toca la pantalla y la fila hecha se pliega en su sitio.
  let modoPintado = null;
  let animar = true;
  let ultimoHtml = "";
  let focoPintado;
  // Al irse una fila, la de abajo sube bajo el ratón: un clic de «hecha» ahí sería sin querer.
  let escudoHasta = 0;
  const A = () => (animar ? " entra" : "");
  const pausa = (ms) => new Promise((r) => setTimeout(r, ms));

  // ── Tiempo ──
  const hoyDia = () => { const d = new Date(); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`; };
  const minutosHasta = (fecha, hora) => {
    if (!fecha || !hora) return null;
    const [h, m] = hora.split(":").map(Number);
    const [a, mes, d] = fecha.split("-").map(Number);
    return Math.round((new Date(a, mes - 1, d, h, m) - new Date()) / 60000);
  };
  const dur = (m) => (m < 60 ? `${m} min` : `${Math.floor(m / 60)} h${m % 60 ? ` ${m % 60} min` : ""}`);
  const DIAS = ["dom", "lun", "mar", "mié", "jue", "vie", "sáb"];
  const fechaCorta = (f) => { if (!f) return ""; const [a, m, d] = f.split("-").map(Number); return `${DIAS[new Date(a, m - 1, d).getDay()]} ${d}`; };
  function dentroDeHorario() {
    const h = S.estado?.config?.horario;
    if (!h) return true;
    const ahora = new Date();
    const hhmm = `${String(ahora.getHours()).padStart(2, "0")}:${String(ahora.getMinutes()).padStart(2, "0")}`;
    return !!h.dias?.[(ahora.getDay() + 6) % 7] && hhmm >= h.desde && hhmm < h.hasta;
  }
  const silenciada = () => Date.now() < silencioHasta;
  const puedeAvisar = () => dentroDeHorario() && !silenciada();

  // ── Tamaño y sitio de la ventana ──
  let ultimoTam = "";
  function ajustar() {
    requestAnimationFrame(() => {
      const arriba = preferencia() === "oculta";
      let w, h;
      if (S.modo === "oculta" && S.conectada) { w = 160; h = 10; }
      else { const r = el.getBoundingClientRect(); w = Math.ceil(r.width + 32); h = Math.ceil(r.height + 26); }
      const clave = `${w}x${h}x${arriba}`;
      if (clave === ultimoTam) return;
      ultimoTam = clave;
      invoke("ajustar_isla", { ancho: w, alto: h, ancla: guardado("ancla", null), arriba }).catch(() => {});
    });
  }

  // ── Qué dice cada burbuja en reposo ──
  const tareas = () => S.estado?.tareas ?? [];
  const aprob = () => S.estado?.aprobaciones;
  function textoTareas(muestra) {
    const t = tareas();
    if (!t.length) return `<span class="ico k-tarea">${ICO.tarea}</span>0<small>tareas</small>`;
    const p = t[0];
    const atras = t.filter((x) => x.grupo === "atrasada" || x.grupo === "mes_anterior").length;
    if (muestra === "proxima") {
      const k = p.tipo === "agenda" ? "agenda" : "tarea";
      return `<span class="ico k-${k}">${ICO[k]}</span><span class="tt">${esc(p.titulo)}</span>${p.hora ? `<span class="m">${esc(p.hora)}</span>` : ""}`;
    }
    let extra = "";
    if (muestra === "numero_falta") {
      const m = p.fecha === hoyDia() ? minutosHasta(p.fecha, p.hora) : null;
      extra = m !== null && m > 0 ? `<span class="m">en ${dur(m)}</span>` : atras ? `<span class="m">${atras} atrasada${atras === 1 ? "" : "s"}</span>` : p.grupo === "hoy" ? '<span class="m">hoy</span>' : "";
    }
    return `<span class="ico k-tarea">${ICO.tarea}</span>${t.length}<small>tarea${t.length === 1 ? "" : "s"}</small>${extra}`;
  }
  function textoAprob() {
    const n = aprob()?.total ?? 0;
    const nuevo = S.novedad && S.recientes.size ? `<span class="nuevo">${S.recientes.size} nueva${S.recientes.size === 1 ? "" : "s"}</span>` : "";
    return `<span class="ico k-aprob">${ICO.aprob}</span>${n}<small>aprobaci${n === 1 ? "ón" : "ones"}</small>${nuevo}`;
  }

  // ── Dibujo ──
  function pintar() {
    animar = S.modo !== modoPintado;
    modoPintado = S.modo;
    if (animar || S.modo !== "abierta") focoPintado = undefined;
    el.classList.toggle("abierta", S.modo === "abierta");
    el.classList.toggle("brilla", S.novedad && S.modo === "reposo");
    let html = "";
    if (!S.conectada) {
      html = S.modo === "abierta" || S.codigo ? panelConectar() : `<div class="bu${A()}"><div class="cp"><span class="ico k-atlas">${ICO.atlas}</span>Conectar ATLAS</div></div>`;
    } else if (S.modo === "oculta") {
      html = "";
    } else if (S.modo === "alerta" && S.alertaActual) {
      const a = S.alertaActual;
      html = `<div class="bu${A()}"><div class="al"><span class="p"></span><span style="flex:1;min-width:0"><small>${esc(a.titulo)}</small><b>${esc(a.texto)}</b></span>${a.hora ? `<span class="m">${esc(a.hora)}</span>` : ""}</div></div>`;
    } else if (S.modo === "abierta") {
      html = panel();
    } else {
      html = reposo();
    }
    if (html !== ultimoHtml) {
      const scroll = animar ? 0 : el.querySelector(".lista")?.scrollTop ?? 0;
      el.innerHTML = html;
      ultimoHtml = html;
      const lista = el.querySelector(".lista");
      if (lista && scroll) lista.scrollTop = scroll;
    }
    document.getElementById("linea")?.remove();
    if (S.conectada && S.modo === "oculta") {
      const l = document.createElement("div");
      l.id = "linea";
      l.className = "linea" + (S.novedad ? " brilla" : "");
      document.body.appendChild(l);
    }
    ajustar();
  }

  function reposo() {
    const e = S.estado;
    const red = S.sinRed ? '<span class="punto" title="Sin conexión"></span>' : "";
    if (!e) return `<div class="bu"><div class="cp"><span class="ico k-atlas">${ICO.atlas}</span><small>Cargando…</small></div></div>`;
    if (!e.persona?.cargo) return `<div class="bu"><div class="cp"><span class="ico k-atlas">${ICO.atlas}</span><small>Pídele al Director que ponga tu cargo en ATLAS</small></div></div>`;
    const bs = e.config?.burbujas ?? [];
    if (!bs.length) return `<div class="bu"><div class="cp"><span class="ico k-atlas">${ICO.atlas}</span><small>Sin burbujas</small></div></div>`;
    const descartar = S.novedad ? `<button class="x" data-descartar aria-label="Descartar">${ICO.x}</button>` : "";
    return bs
      .map((b, i) => {
        const dentro = b.id === "tareas" ? textoTareas(b.muestra) : b.id === "aprobaciones" ? textoAprob() : "";
        if (!dentro) return "";
        const fin = i === bs.length - 1 ? descartar : "";
        return `<div class="bu${A()}${S.sinRed ? " sinred" : ""}" data-burbuja="${esc(b.id)}"><div class="cp">${dentro}${i === 0 ? red : ""}${fin}</div></div>`;
      })
      .join("");
  }

  function cuentaDe(t) {
    if (!t) return { grande: "—", texto: "" };
    const m = t.fecha === hoyDia() ? minutosHasta(t.fecha, t.hora) : null;
    if (m !== null && m > 0) return { grande: `${Math.floor(m / 60)}:${String(m % 60).padStart(2, "0")}`, texto: `para las ${t.hora}` };
    if (t.grupo === "atrasada" || t.grupo === "mes_anterior") return { grande: "Atrasada", texto: t.fecha ? `desde el ${fechaCorta(t.fecha)}` : "" };
    if (t.grupo === "hoy") return { grande: "Hoy", texto: t.hora ? `a las ${t.hora}` : "" };
    return { grande: t.fecha ? fechaCorta(t.fecha) : "Sin fecha", texto: t.hora ? `a las ${t.hora}` : "" };
  }
  const cerrable = (t) => t.tipo === "operativa" || t.tipo === "agenda";

  function panel() {
    const e = S.estado ?? {};
    const ids = (e.config?.burbujas ?? []).map((b) => b.id);
    if (!ids.includes(S.tab)) S.tab = ids[0] ?? "tareas";
    const t = tareas();
    const sig = t[0];
    const c = cuentaDe(sig);
    const k = sig?.tipo === "agenda" ? "agenda" : "tarea";
    const foco = sig
      ? `<span class="et">${sig.grupo === "atrasada" || sig.grupo === "mes_anterior" ? "Lo más urgente" : "Ahora te toca"}</span>
         <h3>${esc(sig.titulo)}</h3>
         <span class="chip"><span class="ico k-${k}" style="width:18px;height:18px">${ICO[k].replace("<svg", '<svg style="width:10px;height:10px"')}</span><span>${esc(sig.cliente)}</span></span>
         <div class="cuenta"><span class="grande">${esc(c.grande)}</span><small>${esc(c.texto)}</small></div>
         <div class="acc">${cerrable(sig) ? (S.hechas.has(sig.id) ? `<button class="btn p hecho" disabled>✓ Hecha</button>` : `<button class="btn p" data-cerrar="${esc(sig.id)}">Marcar hecha</button>`) : ""}<button class="btn s" data-abrir="${esc(sig.ruta)}">Abrir en ATLAS</button></div>`
      : `<span class="et">Al día</span><h3>No tienes tareas abiertas.</h3>`;
    const tabs = ids
      .map((id) => {
        const n = id === "tareas" ? t.length : aprob()?.total ?? 0;
        return `<button role="tab" data-tab="${esc(id)}" aria-selected="${S.tab === id}">${id === "tareas" ? "Tareas" : "Aprobaciones"} <em>${n}</em></button>`;
      })
      .join("");
    let lista = "";
    if (S.tab === "tareas") {
      lista = t.length
        ? t.map((x) => {
            const m = x.fecha === hoyDia() ? minutosHasta(x.fecha, x.hora) : null;
            const urge = x.grupo === "atrasada" || x.grupo === "mes_anterior" || (m !== null && m <= 60);
            const cuando = x.hora && x.fecha === hoyDia() ? x.hora : x.grupo === "hoy" ? "Hoy" : x.fecha ? fechaCorta(x.fecha) : "";
            return `<div class="li${S.hechas.has(x.id) ? " hecha" : ""}" data-fila="${esc(x.id)}">${cerrable(x) ? `<button class="chk" data-cerrar="${esc(x.id)}" aria-label="Marcar hecha"></button>` : `<span class="ico k-contenido" style="width:22px;height:22px">${ICO.contenido.replace("<svg", '<svg style="width:11px;height:11px"')}</span>`}<div class="tx" data-abrir="${esc(x.ruta)}"><div class="tt2">${esc(x.titulo)}</div><div class="sub">${esc(x.cliente)}${x.tipo === "agenda" ? " · Agenda" : ""}</div></div><span class="m${urge ? " urge" : ""}">${esc(cuando)}</span></div>`;
          }).join("")
        : '<div class="vacio">Nada pendiente por ahora.</div>';
    } else {
      const items = aprob()?.items ?? [];
      lista = items.length
        ? items.map((a) => `<div class="li${S.recientes.has(a.id) ? " recien" : ""}"><span class="ico k-aprob">${ICO.aprob}</span><div class="tx" data-abrir="${esc(a.ruta)}"><div class="tt2">${esc(a.titulo)}</div><div class="sub">${esc(a.cliente)}${a.detalle ? " · " + esc(a.detalle) : ""}</div></div><span class="ir">${ICO.ir}</span></div>`).join("")
        : '<div class="vacio">Nada espera tu aprobación.</div>';
    }
    const estadoPie = S.sinRed
      ? '<span class="red">Sin conexión · lo último que se sabía</span>'
      : S.actualizado
        ? `Actualizado a las ${S.actualizado.toLocaleTimeString("es", { hour: "2-digit", minute: "2-digit" })}`
        : "";
    const sil = silenciada() ? ` · silenciada hasta las ${new Date(silencioHasta).toLocaleTimeString("es", { hour: "2-digit", minute: "2-digit" })}` : "";
    const chat = e.persona?.cargo === "director" ? `<button class="btn s" data-chat title="Ctrl + Shift + Espacio">${ICO.chat}Pregúntale a ATLAS</button>` : "";
    // Cambió lo más urgente (se cerró el de arriba): solo el foco se funde, el panel no se mueve.
    const cambiaFoco = !animar && focoPintado !== undefined && focoPintado !== (sig?.id ?? null);
    focoPintado = sig?.id ?? null;
    return `<div class="bu${A()} panel"><div class="foco${cambiaFoco ? " cambia" : ""}">${foco}</div><div class="lado"><div class="tabs" role="tablist">${tabs}</div><div class="lista">${lista}</div><div class="pie">${estadoPie}${sil}${chat}</div></div></div>`;
  }

  function panelConectar() {
    if (!S.codigo) {
      return `<div class="bu${A()} con"><h3>Conectar con ATLAS</h3><p>La isla te muestra tus tareas y lo que espera tu aprobación. Para eso, conecta esta computadora a tu usuario de ATLAS.</p><div class="acc"><button class="btn p" data-accion="pedir">Conectar</button></div></div>`;
    }
    return `<div class="bu${A()} con"><h3>Tu código</h3><p>Se abrió ATLAS. Inicia sesión, escribe este código si te lo pide y pulsa <b>Aprobar</b>.</p><div class="codigo">${esc(S.codigo.codigo)}</div><div class="acc"><button class="btn s" data-accion="abrir-conectar">Abrir ATLAS otra vez</button><button class="btn s" data-accion="pedir">Pedir otro código</button></div></div>`;
  }

  // ── Mostrar y esconder ──
  const escondida = () => preferencia() === "oculta";
  function bajar() {
    clearTimeout(esconderEn);
    if (S.modo === "oculta") { S.modo = "reposo"; pintar(); }
  }
  function subir(espera = 1100) {
    clearTimeout(esconderEn);
    if (!escondida() || !S.conectada) return;
    esconderEn = setTimeout(() => {
      if (S.novedad || S.modo === "abierta" || S.modo === "alerta" || arrastre) return;
      S.modo = "oculta";
      pintar();
    }, espera);
  }

  // ── Avisos (se estira unos segundos y queda brillando hasta que la tocas) ──
  function encolar(a) { S.alertas.push(a); siguienteAlerta(); }
  function siguienteAlerta() {
    if (S.modo === "abierta" || S.modo === "alerta" || !S.alertas.length) return;
    S.alertaActual = S.alertas.shift();
    S.novedad = true;
    S.modo = "alerta";
    pintar();
    setTimeout(() => {
      if (S.modo === "alerta") {
        S.modo = "reposo";
        S.alertaActual = null;
        pintar();
        setTimeout(siguienteAlerta, 600);
      }
    }, 5000);
  }
  function aviso(texto) {
    toastEl.textContent = texto;
    toastEl.classList.add("ver");
    setTimeout(() => toastEl.classList.remove("ver"), 3500);
  }
  function marcarAvisado(k) {
    const dia = hoyDia();
    if (avisados.dia !== dia) avisados = { dia, k: [] };
    avisados.k.push(k);
    guardar("avisados", avisados);
  }
  const yaAvisado = (k) => avisados.dia === hoyDia() && avisados.k?.includes(k);

  function compararYAvisar(antes, ahora) {
    const av = ahora.config?.avisos ?? {};
    if (!antes || !puedeAvisar()) return;
    const tAntes = new Map((antes.tareas ?? []).map((t) => [t.id, t]));
    for (const t of ahora.tareas ?? []) {
      const previa = tAntes.get(t.id);
      if (!previa && av.tareaNueva) encolar({ titulo: `Nueva tarea · ${t.cliente}`, texto: t.titulo, hora: t.hora });
      if (av.vencida && previa && previa.grupo !== "atrasada" && t.grupo === "atrasada" && !yaAvisado(`v:${t.id}`)) {
        marcarAvisado(`v:${t.id}`);
        encolar({ titulo: `Se venció · ${t.cliente}`, texto: t.titulo });
      }
    }
    const aAntes = new Set((antes.aprobaciones?.items ?? []).map((a) => a.id));
    for (const a of ahora.aprobaciones?.items ?? []) {
      if (aAntes.has(a.id)) continue;
      S.recientes.add(a.id);
      if (av.aprobacionNueva) encolar({ titulo: `Espera tu aprobación · ${a.cliente}`, texto: a.titulo });
    }
  }

  // Cada medio minuto: lo que está por vencer y el resumen del día (no dependen de ATLAS).
  function revisarReloj() {
    const e = S.estado;
    if (!e) return;
    const av = e.config?.avisos ?? {};
    if (puedeAvisar() && av.porVencer) {
      for (const t of e.tareas ?? []) {
        if (t.fecha !== hoyDia() || !t.hora) continue;
        const m = minutosHasta(t.fecha, t.hora);
        if (m > 0 && m <= (av.porVencerMinutos ?? 60) && !yaAvisado(`p:${t.id}`)) {
          marcarAvisado(`p:${t.id}`);
          encolar({ titulo: `Vence en ${dur(m)} · ${t.cliente}`, texto: t.titulo, hora: t.hora });
        }
      }
    }
    const h = e.config?.horario;
    if (av.resumenDia && h && !silenciada()) {
      const ahora = new Date();
      const hhmm = `${String(ahora.getHours()).padStart(2, "0")}:${String(ahora.getMinutes()).padStart(2, "0")}`;
      if (hhmm >= h.hasta && !yaAvisado("resumen")) {
        marcarAvisado("resumen");
        encolar({ titulo: "Resumen del día", texto: `${(e.tareas ?? []).length} tareas y ${e.aprobaciones?.total ?? 0} aprobaciones siguen abiertas` });
      }
    }
    if (S.modo === "reposo" || S.modo === "abierta") pintar();
  }

  // ── Hablar con ATLAS ──
  let cargando = false;
  async function cargar() {
    if (!S.conectada || cargando) return;
    cargando = true;
    try {
      const nuevo = await invoke("api_get", { ruta: "/api/isla/estado" });
      const antes = S.estado;
      S.estado = nuevo;
      S.sinRed = false;
      S.actualizado = new Date();
      compararYAvisar(antes, nuevo);
      invoke("activar_chat", { activo: nuevo.persona?.cargo === "director" }).catch(() => {});
      guardar("resumen-isla", { nombre: nuevo.persona?.nombre, cargo: nuevo.persona?.cargo, tareas: nuevo.tareas?.length ?? 0, aprobaciones: nuevo.aprobaciones?.total ?? 0, programas: Array.isArray(nuevo.programas) ? nuevo.programas : null, a: Date.now() });
    } catch (err) {
      cargando = false;
      if (String(err) === "desconectada") return desconectada();
      S.sinRed = true;
    }
    cargando = false;
    if (S.modo === "reposo" || S.modo === "abierta") pintar();
    programar();
  }
  function programar() {
    clearTimeout(temporizador);
    const min = S.estado?.config?.revisarCadaMin ?? 5;
    temporizador = setTimeout(cargar, (S.sinRed ? 1 : min) * 60_000);
  }
  function desconectada() {
    S.conectada = false;
    S.estado = null;
    S.codigo = null;
    S.modo = "reposo";
    clearTimeout(temporizador);
    invoke("activar_chat", { activo: false }).catch(() => {});
    pintar();
  }

  /** Marca en su sitio (sin repintar el panel) la fila y el botón de una tarea que se cierra. */
  function marcarEnPantalla(id, hecha) {
    for (const li of el.querySelectorAll(`[data-fila="${CSS.escape(id)}"]`)) li.classList.toggle("hecha", hecha);
    const b = el.querySelector(`.foco [data-cerrar="${CSS.escape(id)}"]`);
    if (b && hecha) { b.disabled = true; b.classList.add("hecho"); b.textContent = "✓ Hecha"; }
    ultimoHtml = ""; // la pantalla ya no es la del último dibujo: el próximo repinta sí o sí
  }
  /** Pliega la fila (alto, márgenes y opacidad a 0) para que las de abajo suban deslizándose. */
  async function plegar(id) {
    const filas = [...el.querySelectorAll(`[data-fila="${CSS.escape(id)}"]`)];
    // Desde que empieza a plegarse, la de abajo ya va subiendo bajo el ratón.
    escudoHasta = Date.now() + 280 + 800;
    for (const li of filas) {
      li.style.height = `${li.offsetHeight}px`;
      li.classList.add("sale");
    }
    void el.offsetHeight; // fija el alto de partida antes de animar
    for (const li of filas) {
      li.style.height = "0px";
    }
    if (filas.length) await pausa(280);
  }

  async function cerrar(id) {
    const t = tareas().find((x) => x.id === id);
    if (!t || S.hechas.has(id) || Date.now() < escudoHasta) return;
    S.hechas.add(id);
    marcarEnPantalla(id, true);
    const inicio = Date.now();
    let cerrada = false;
    const cambio = t.tipo === "agenda"
      ? { id: crypto.randomUUID(), tipo: "cerrar_agenda", itemId: t.id }
      : { id: crypto.randomUUID(), tipo: "cerrar_tarea", tareaId: t.id };
    try {
      const r = await invoke("api_post", { ruta: "/api/isla/sincronizar", cuerpo: { cambios: [cambio] } });
      const res = r?.resultados?.[0];
      if (res?.estado === "ok" || res?.estado === "ya_estaba") {
        cerrada = true;
        // Que el ✓ se alcance a ver aunque ATLAS conteste al instante.
        await pausa(Math.max(0, 450 - (Date.now() - inicio)));
        await plegar(id);
        S.estado.tareas = tareas().filter((x) => x.id !== id);
        setTimeout(cargar, 1500); // una tarjeta que se repite vuelve con su próxima fecha
      } else {
        aviso(res?.motivo ?? "No se pudo cerrar.");
      }
    } catch (err) {
      S.hechas.delete(id);
      if (String(err) === "desconectada") return desconectada();
      aviso("Sin conexión: no se pudo cerrar. Inténtalo cuando vuelva el internet.");
    } finally {
      S.hechas.delete(id);
      if (!cerrada) marcarEnPantalla(id, false);
      pintar();
    }
  }

  // ── Conexión ──
  let sondeo = null;
  async function pedirCodigo() {
    try {
      S.codigo = await invoke("pedir_codigo");
      S.modo = "abierta";
      pintar();
      invoke("abrir_atlas", { ruta: S.codigo.ruta }).catch(() => {});
      clearInterval(sondeo);
      sondeo = setInterval(revisarCodigo, 3000);
    } catch (err) {
      aviso(String(err));
    }
  }
  async function revisarCodigo() {
    try {
      const r = await invoke("revisar_codigo");
      if (r === "esperando") return;
      clearInterval(sondeo);
      if (r === "listo") {
        conectada();
      } else {
        S.codigo = null;
        pintar();
        aviso("El código venció. Pide otro.");
      }
    } catch { /* sin red: se sigue intentando */ }
  }
  function conectada() {
    S.conectada = true;
    S.codigo = null;
    S.modo = escondida() ? "oculta" : "reposo";
    guardar("d21-conexion", Date.now()); // el launcher se entera
    pintar();
    cargar();
  }

  // ── Arrastre propio (sin el panel de «acomodar ventanas» de Windows) ──
  let arrastre = null;
  el.addEventListener("pointerdown", async (e) => {
    if (e.button !== 0 || S.modo === "abierta" || S.codigo || e.target.closest("button")) return;
    const p = await ventana.outerPosition();
    arrastre = { sx: e.screenX, sy: e.screenY, wx: p.x, wy: p.y, movida: false, burbuja: e.target.closest("[data-burbuja]")?.dataset.burbuja };
    try { el.setPointerCapture(e.pointerId); } catch {}
  });
  let pendienteMover = null;
  el.addEventListener("pointermove", (e) => {
    if (!arrastre) return;
    const dpr = window.devicePixelRatio || 1;
    const dx = (e.screenX - arrastre.sx) * dpr, dy = (e.screenY - arrastre.sy) * dpr;
    if (!arrastre.movida && Math.abs(dx) + Math.abs(dy) < 5) return;
    arrastre.movida = true;
    el.classList.add("arrastrando");
    // Escondida vive pegada arriba: solo se mueve de lado.
    pendienteMover = { x: Math.round(arrastre.wx + dx), y: Math.round(escondida() ? arrastre.wy : arrastre.wy + dy) };
    requestAnimationFrame(() => { if (pendienteMover) { invoke("mover_isla", pendienteMover).catch(() => {}); pendienteMover = null; } });
  });
  el.addEventListener("pointerup", async (e) => {
    const a = arrastre;
    arrastre = null;
    el.classList.remove("arrastrando");
    try { el.releasePointerCapture(e.pointerId); } catch {}
    if (!a) return;
    if (a.movida) {
      const [p, t] = await Promise.all([ventana.outerPosition(), ventana.outerSize()]);
      guardar("ancla", { x: p.x + t.width / 2, y: p.y });
      return;
    }
    if (a.burbuja) S.tab = a.burbuja;
    abrirPanel();
  });

  // ── Interacción ──
  function abrirPanel() {
    if (!S.conectada) { S.modo = "abierta"; return pintar(); }
    if (S.novedad && S.recientes.size) S.tab = "aprobaciones";
    S.novedad = false;
    S.modo = "abierta";
    pintar();
    // Al abrirla se pide lo último (sin esperar la vuelta de 5 min): lo que se acaba de aprobar
    // en ATLAS ya no debe aparecer. Medio minuto de margen para no repetir pedidos seguidos.
    if (!S.actualizado || Date.now() - S.actualizado.getTime() > 30_000) cargar();
  }
  function cerrarPanel() {
    if (S.modo !== "abierta" || S.codigo) return;
    S.recientes.clear();
    S.modo = "reposo";
    pintar();
    subir(1500);
    setTimeout(siguienteAlerta, 400);
  }
  el.addEventListener("click", (e) => {
    if (e.target.closest("[data-descartar]")) {
      S.novedad = false; S.recientes.clear(); S.alertas = [];
      S.modo = escondida() ? "oculta" : "reposo";
      return pintar();
    }
    const a = e.target.closest("[data-accion]");
    if (a?.dataset.accion === "pedir") return pedirCodigo();
    if (a?.dataset.accion === "abrir-conectar") return invoke("abrir_atlas", { ruta: S.codigo?.ruta ?? null });
    const c = e.target.closest("[data-cerrar]");
    if (c) return cerrar(c.dataset.cerrar);
    const tab = e.target.closest("[data-tab]");
    if (tab) { S.tab = tab.dataset.tab; return pintar(); }
    if (e.target.closest("[data-chat]")) return invoke("abrir_chat").catch(() => {});
    const ab = e.target.closest("[data-abrir]");
    if (ab) return invoke("abrir_atlas", { ruta: ab.dataset.abrir });
    if (!S.conectada && S.modo !== "abierta") { S.modo = "abierta"; return pintar(); }
  });
  // Escondida: baja si el ratón se queda un instante en la línea; sube al irse.
  let espera = null;
  document.addEventListener("mouseenter", () => {
    clearTimeout(esconderEn);
    if (S.modo === "oculta") { clearTimeout(espera); espera = setTimeout(bajar, 350); }
  });
  document.addEventListener("mouseleave", () => { clearTimeout(espera); if (S.modo === "reposo") subir(); });
  window.addEventListener("blur", () => cerrarPanel());
  document.addEventListener("keydown", (e) => { if (e.key === "Escape") { S.codigo = null; cerrarPanel(); } });

  // Lo que cambia el launcher (comparten este almacén) y lo que llega del ícono junto al reloj.
  window.addEventListener("storage", (e) => {
    if (e.key === "isla-modo") { S.modo = escondida() && !S.novedad ? "oculta" : "reposo"; ultimoTam = ""; pintar(); }
    if (e.key === "ancla") { ultimoTam = ""; ajustar(); }
    if (e.key === "isla-ver") { bajar(); subir(4000); }
    if (e.key === "d21-conexion") { invoke("estado_conexion").then((c) => (c ? conectada() : desconectada())).catch(() => {}); }
  });
  T.event.listen("silenciar", ({ payload }) => {
    if (payload === "nada") silencioHasta = 0;
    else if (S.estado?.config && !S.estado.config.silenciable) { aviso("El Director desactivó el silencio de la isla."); return; }
    else if (payload === "hora") silencioHasta = Date.now() + 3_600_000;
    else { const m = new Date(); m.setDate(m.getDate() + 1); m.setHours(7, 0, 0, 0); silencioHasta = m.getTime(); }
    guardar("silencioHasta", silencioHasta);
    S.alertas = [];
    pintar();
  });
  T.event.listen("desconectada", desconectada);
  T.event.listen("centrar", () => { try { localStorage.removeItem("ancla"); } catch {} ultimoTam = ""; ajustar(); });

  // ── Arranque ──
  (async () => {
    S.conectada = await invoke("estado_conexion").catch(() => false);
    S.modo = S.conectada && escondida() ? "oculta" : "reposo";
    pintar();
    if (!guardado("isla-pausada", false)) await invoke("mostrar_isla", { visible: true }).catch(() => {});
    if (S.conectada) cargar();
    setInterval(revisarReloj, 30_000);
  })();
})();
