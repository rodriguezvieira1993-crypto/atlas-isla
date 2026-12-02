// LA ISLA DE ATLAS (paso 3 del plan). Todo pedido a ATLAS pasa por la parte nativa (Rust): aquí
// solo se dibuja. La configuración (qué burbujas, qué avisos, horario, cada cuánto) la manda
// ATLAS en cada respuesta, según lo que el Director dejó en Parámetros › Isla de escritorio.
(() => {
  const T = window.__TAURI__;
  const invoke = T.core.invoke;
  const el = document.getElementById("isla");
  const toastEl = document.getElementById("toast");

  const ICO = {
    tarea: '<svg viewBox="0 0 24 24"><path d="M9 11l3 3 8-8"/><path d="M20 12v6a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h9"/></svg>',
    agenda: '<svg viewBox="0 0 24 24"><rect x="3" y="5" width="18" height="16" rx="2"/><path d="M3 10h18M8 3v4M16 3v4"/></svg>',
    cliente: '<svg viewBox="0 0 24 24"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/></svg>',
    contenido: '<svg viewBox="0 0 24 24"><rect x="3" y="3" width="18" height="18" rx="3"/><circle cx="9" cy="9" r="2"/><path d="M21 15l-5-5L5 21"/></svg>',
    aviso: '<svg viewBox="0 0 24 24"><path d="M18 8A6 6 0 0 0 6 8c0 7-3 9-3 9h18s-3-2-3-9"/><path d="M13.7 21a2 2 0 0 1-3.4 0"/></svg>',
    ok: '<svg viewBox="0 0 24 24"><path d="M5 12l5 5L20 7"/></svg>',
    atlas: '<svg viewBox="0 0 24 24"><path d="M12 3l8 18H4z"/></svg>',
  };
  const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const guardado = (k, d) => { try { return JSON.parse(localStorage.getItem(k)) ?? d; } catch { return d; } };
  const guardar = (k, v) => { try { localStorage.setItem(k, JSON.stringify(v)); } catch {} };

  // ── Estado ──
  const S = {
    conectada: false,
    estado: null, // lo último que dijo ATLAS
    sinRed: false,
    actualizado: null,
    modo: "compacta", // compacta | alerta | abierta | conectar
    tab: "tareas",
    sobre: false,
    codigo: null, // { codigo, ruta, venceAt } mientras se conecta
    alertas: [],
    alertaActual: null,
    cerrando: new Set(),
  };
  let silencioHasta = guardado("silencioHasta", 0);
  let avisados = guardado("avisados", {});
  let temporizador = null;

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
  const fechaCorta = (f) => { if (!f) return ""; const [a, m, d] = f.split("-").map(Number); const x = new Date(a, m - 1, d); return `${DIAS[x.getDay()]} ${d}`; };
  function dentroDeHorario() {
    const h = S.estado?.config?.horario;
    if (!h) return true;
    const ahora = new Date();
    const idx = (ahora.getDay() + 6) % 7; // lunes = 0
    const hhmm = `${String(ahora.getHours()).padStart(2, "0")}:${String(ahora.getMinutes()).padStart(2, "0")}`;
    return !!h.dias?.[idx] && hhmm >= h.desde && hhmm < h.hasta;
  }
  const silenciada = () => Date.now() < silencioHasta;
  const puedeAvisar = () => dentroDeHorario() && !silenciada();

  // ── Tamaño de la ventana: la isla + el margen de la sombra ──
  let ultimoTam = "";
  function ajustar() {
    requestAnimationFrame(() => {
      const r = el.getBoundingClientRect();
      const w = Math.ceil(r.width + 32), h = Math.ceil(r.height + 26);
      const clave = `${w}x${h}`;
      if (clave === ultimoTam) return;
      ultimoTam = clave;
      invoke("ajustar_isla", { ancho: w, alto: h, ancla: guardado("ancla", null) }).catch(() => {});
    });
  }

  // ── Qué dice cada burbuja en reposo ──
  const tareas = () => S.estado?.tareas ?? [];
  const pend = () => S.estado?.pendientes;
  function textoTareas(muestra) {
    const t = tareas();
    if (!t.length) return `<span class="ico k-tarea">${ICO.tarea}</span>0<small>tareas</small>`;
    const p = t[0];
    const atras = t.filter((x) => x.grupo === "atrasada" || x.grupo === "mes_anterior").length;
    if (muestra === "proxima") {
      return `<span class="ico k-${p.tipo === "agenda" ? "agenda" : "tarea"}">${ICO[p.tipo === "agenda" ? "agenda" : "tarea"]}</span><span class="tt">${esc(p.titulo)}</span>${p.hora ? `<span class="m">${esc(p.hora)}</span>` : ""}`;
    }
    let extra = "";
    if (muestra === "numero_falta") {
      const m = p.fecha === hoyDia() ? minutosHasta(p.fecha, p.hora) : null;
      extra = m !== null && m > 0 ? `<span class="m">en ${dur(m)}</span>` : atras ? `<span class="m">${atras} atrasada${atras === 1 ? "" : "s"}</span>` : p.grupo === "hoy" ? '<span class="m">hoy</span>' : "";
    }
    return `<span class="ico k-tarea">${ICO.tarea}</span>${t.length}<small>tarea${t.length === 1 ? "" : "s"}</small>${extra}`;
  }
  function textoPendientes(muestra) {
    const p = pend();
    const n = p?.total ?? 0;
    const cli = muestra === "numero_cliente" && p?.cliente ? `<small>· ${p.cliente} del cliente</small>` : "";
    return `<span class="ico k-cliente">${ICO.cliente}</span>${n}<small>pendiente${n === 1 ? "" : "s"}</small>${cli}`;
  }

  // ── Dibujo ──
  function pintar() {
    el.classList.toggle("abierta", S.modo === "abierta");
    let html = "";
    if (!S.conectada) {
      html = S.modo === "abierta" || S.codigo ? panelConectar() : `<div class="bu entra"><div class="cp"><span class="ico k-atlas">${ICO.atlas}</span>Conectar ATLAS</div></div>`;
    } else if (S.modo === "alerta" && S.alertaActual) {
      const a = S.alertaActual;
      html = `<div class="bu entra"><div class="al"><span class="p"></span><span style="flex:1;min-width:0"><small>${esc(a.titulo)}</small><b>${esc(a.texto)}</b></span>${a.hora ? `<span class="m">${esc(a.hora)}</span>` : ""}</div></div>`;
    } else if (S.modo === "abierta") {
      html = panel();
    } else {
      html = reposo();
    }
    el.innerHTML = html;
    ajustar();
  }

  function reposo() {
    const e = S.estado;
    const red = S.sinRed ? '<span class="punto" title="Sin conexión"></span>' : "";
    if (!e) return `<div class="bu"><div class="cp"><span class="ico k-atlas">${ICO.atlas}</span><small>Cargando…</small></div></div>`;
    if (!e.persona?.cargo) return `<div class="bu"><div class="cp"><span class="ico k-atlas">${ICO.atlas}</span><small>Pídele al Director que ponga tu cargo en ATLAS</small></div></div>`;
    const bs = e.config?.burbujas ?? [];
    if (!bs.length) return `<div class="bu"><div class="cp"><span class="ico k-atlas">${ICO.atlas}</span><small>Sin burbujas</small></div></div>`;
    return bs
      .map((b, i) => {
        const dentro = b.id === "tareas" ? textoTareas(b.muestra) : b.id === "pendientes" ? textoPendientes(b.muestra) : "";
        return dentro ? `<div class="bu${S.sinRed ? " sinred" : ""}" data-burbuja="${esc(b.id)}"><div class="cp">${dentro}${i === 0 ? red : ""}</div></div>` : "";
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
    const foco = sig
      ? `<span class="et">${sig.grupo === "atrasada" || sig.grupo === "mes_anterior" ? "Lo más urgente" : "Ahora te toca"}</span>
         <h3>${esc(sig.titulo)}</h3>
         <span class="chip"><span class="ico k-${sig.tipo === "agenda" ? "agenda" : "tarea"}" style="width:18px;height:18px">${ICO[sig.tipo === "agenda" ? "agenda" : "tarea"].replace("<svg", '<svg style="width:10px;height:10px"')}</span><span>${esc(sig.cliente)}</span></span>
         <div class="cuenta"><span class="grande">${esc(c.grande)}</span><small>${esc(c.texto)}</small></div>
         <div class="acc">${cerrable(sig) ? `<button class="btn p" data-cerrar="${esc(sig.id)}" ${S.cerrando.has(sig.id) ? "disabled" : ""}>Marcar hecha</button>` : ""}<button class="btn s" data-abrir="${esc(sig.ruta)}">Abrir en ATLAS</button></div>`
      : `<span class="et">Al día</span><h3>No tienes tareas abiertas.</h3>`;
    const tabs = ids
      .map((id) => {
        const n = id === "tareas" ? t.length : pend()?.total ?? 0;
        return `<button role="tab" data-tab="${esc(id)}" aria-selected="${S.tab === id}">${id === "tareas" ? "Tareas" : "Pendientes"} <em>${n}</em></button>`;
      })
      .join("");
    let lista = "";
    if (S.tab === "tareas") {
      lista = t.length
        ? t.map((x) => {
            const m = x.fecha === hoyDia() ? minutosHasta(x.fecha, x.hora) : null;
            const urge = x.grupo === "atrasada" || x.grupo === "mes_anterior" || (m !== null && m <= 60);
            const cuando = x.hora && x.fecha === hoyDia() ? x.hora : x.grupo === "hoy" ? "Hoy" : x.fecha ? fechaCorta(x.fecha) : "";
            return `<div class="li">${cerrable(x) ? `<button class="chk" data-cerrar="${esc(x.id)}" aria-label="Marcar hecha" ${S.cerrando.has(x.id) ? "disabled" : ""}></button>` : `<span class="ico k-contenido" style="width:22px;height:22px">${ICO.contenido.replace("<svg", '<svg style="width:11px;height:11px"')}</span>`}<div class="tx" data-abrir="${esc(x.ruta)}"><div class="tt2">${esc(x.titulo)}</div><div class="sub">${esc(x.cliente)}${x.tipo === "agenda" ? " · Agenda" : ""}</div></div><span class="m${urge ? " urge" : ""}">${esc(cuando)}</span></div>`;
          }).join("")
        : '<div class="vacio">Nada pendiente por ahora.</div>';
    } else {
      const items = pend()?.items ?? [];
      lista = items.length
        ? items.map((p) => `<div class="li"><span class="ico k-${esc(p.tipo)}">${ICO[p.tipo] ?? ICO.aviso}</span><div class="tx" data-abrir="${esc(p.ruta)}"><div class="tt2">${esc(p.titulo)}</div><div class="sub">${esc(p.cliente)}</div></div></div>`).join("")
        : '<div class="vacio">Sin pendientes.</div>';
    }
    const pie = S.sinRed
      ? '<span class="red">Sin conexión · muestra lo último que se sabía</span>'
      : S.actualizado
        ? `Actualizado a las ${S.actualizado.toLocaleTimeString("es", { hour: "2-digit", minute: "2-digit" })}`
        : "";
    const sil = silenciada() ? ` · silenciada hasta las ${new Date(silencioHasta).toLocaleTimeString("es", { hour: "2-digit", minute: "2-digit" })}` : "";
    return `<div class="bu entra panel"><div class="foco">${foco}</div><div class="lado"><div class="tabs" role="tablist">${tabs}</div><div class="lista">${lista}</div><div class="pie">${pie}${sil}</div></div></div>`;
  }

  function panelConectar() {
    if (!S.codigo) {
      return `<div class="bu entra con"><h3>Conectar con ATLAS</h3><p>La isla te muestra tus tareas y pendientes. Para eso, conecta esta computadora a tu usuario de ATLAS.</p><div class="acc"><button class="btn p" data-accion="pedir">Conectar</button></div></div>`;
    }
    return `<div class="bu entra con"><h3>Tu código</h3><p>Se abrió ATLAS. Inicia sesión, escribe este código si te lo pide y pulsa <b>Aprobar</b>.</p><div class="codigo">${esc(S.codigo.codigo)}</div><div class="acc"><button class="btn s" data-accion="abrir-conectar">Abrir ATLAS otra vez</button><button class="btn s" data-accion="pedir">Pedir otro código</button></div></div>`;
  }

  // ── Mostrar un aviso (se estira unos segundos y vuelve) ──
  function encolar(a) {
    S.alertas.push(a);
    siguienteAlerta();
  }
  function siguienteAlerta() {
    if (S.modo !== "compacta" || S.sobre || !S.alertas.length) return;
    S.alertaActual = S.alertas.shift();
    S.modo = "alerta";
    pintar();
    setTimeout(() => {
      if (S.modo === "alerta") {
        S.modo = "compacta";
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

  // ── Qué cambió desde la última vez → avisos ──
  function marcarAvisado(k) {
    const dia = hoyDia();
    if (avisados.dia !== dia) avisados = { dia, k: [] };
    avisados.k.push(k);
    guardar("avisados", avisados);
  }
  const yaAvisado = (k) => avisados.dia === hoyDia() && avisados.k?.includes(k);

  function compararYAvisar(antes, ahora) {
    const av = ahora.config?.avisos ?? {};
    if (!puedeAvisar()) return;
    const tAntes = new Map((antes?.tareas ?? []).map((t) => [t.id, t]));
    for (const t of ahora.tareas ?? []) {
      const previa = tAntes.get(t.id);
      if (antes && !previa && av.tareaNueva) encolar({ titulo: `Nueva tarea · ${t.cliente}`, texto: t.titulo, hora: t.hora });
      if (av.vencida && previa && previa.grupo !== "atrasada" && t.grupo === "atrasada" && !yaAvisado(`v:${t.id}`)) {
        marcarAvisado(`v:${t.id}`);
        encolar({ titulo: `Se venció · ${t.cliente}`, texto: t.titulo });
      }
    }
    if (antes && av.pendienteCliente && (ahora.pendientes?.cliente ?? 0) > (antes.pendientes?.cliente ?? 0)) {
      const p = (ahora.pendientes?.items ?? []).find((x) => x.tipo === "cliente");
      encolar({ titulo: "Nuevo pendiente del cliente", texto: p ? `${p.cliente} · ${p.titulo}` : "Revisa tus pendientes" });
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
        encolar({ titulo: "Resumen del día", texto: `${(e.tareas ?? []).length} tareas y ${e.pendientes?.total ?? 0} pendientes siguen abiertos` });
      }
    }
    if (S.modo !== "alerta") pintar();
  }

  // ── Hablar con ATLAS ──
  async function cargar() {
    if (!S.conectada) return;
    try {
      const nuevo = await invoke("api_get", { ruta: "/api/isla/estado" });
      const antes = S.estado;
      S.estado = nuevo;
      S.sinRed = false;
      S.actualizado = new Date();
      compararYAvisar(antes, nuevo);
    } catch (err) {
      if (String(err) === "desconectada") return desconectada();
      S.sinRed = true;
    }
    if (S.modo !== "alerta") pintar();
    programar();
  }
  function programar() {
    clearTimeout(temporizador);
    const min = S.estado?.config?.revisarCadaMin ?? 5;
    // Sin red se reintenta antes: en cuanto vuelva, se ve.
    temporizador = setTimeout(cargar, (S.sinRed ? 1 : min) * 60_000);
  }
  function desconectada() {
    S.conectada = false;
    S.estado = null;
    S.codigo = null;
    S.modo = "compacta";
    clearTimeout(temporizador);
    pintar();
  }

  async function cerrar(id) {
    const t = tareas().find((x) => x.id === id);
    if (!t || S.cerrando.has(id)) return;
    S.cerrando.add(id);
    pintar();
    const cambio = t.tipo === "agenda"
      ? { id: crypto.randomUUID(), tipo: "cerrar_agenda", itemId: t.id }
      : { id: crypto.randomUUID(), tipo: "cerrar_tarea", tareaId: t.id };
    try {
      const r = await invoke("api_post", { ruta: "/api/isla/sincronizar", cuerpo: { cambios: [cambio] } });
      const res = r?.resultados?.[0];
      if (res?.estado === "ok" || res?.estado === "ya_estaba") {
        S.estado.tareas = tareas().filter((x) => x.id !== id);
        setTimeout(cargar, 1500); // una tarjeta que se repite vuelve con su próxima fecha
      } else {
        aviso(res?.motivo ?? "No se pudo cerrar.");
      }
    } catch (err) {
      if (String(err) === "desconectada") return desconectada();
      aviso("Sin conexión: no se pudo cerrar. Inténtalo cuando vuelva el internet.");
    } finally {
      S.cerrando.delete(id);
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
        S.conectada = true;
        S.codigo = null;
        S.modo = "compacta";
        pintar();
        cargar();
      } else {
        S.codigo = null;
        pintar();
        aviso("El código venció. Pide otro.");
      }
    } catch {
      // Sin red: se sigue intentando.
    }
  }

  // ── Interacción ──
  function abrir() {
    if (S.modo === "abierta") return;
    S.modo = "abierta";
    pintar();
  }
  function cerrarPanel() {
    if (S.modo !== "abierta" || S.codigo) return;
    S.modo = "compacta";
    pintar();
    setTimeout(siguienteAlerta, 400);
  }
  // Se abre SOLO con clic (piloto 2026-12-01: abrir al pasar el ratón tapaba las pestañas). Al
  // pasar el ratón solo se ilumina (CSS). Arrastrarla la mueve; soltarla deja su sitio guardado.
  let pulsado = null;
  let arrastrada = false;
  let moviendo = false;
  el.addEventListener("mousedown", (e) => {
    arrastrada = false; // cada pulsación empieza siendo un clic
    if (e.button !== 0 || S.modo === "abierta" || S.codigo) return;
    pulsado = { x: e.screenX, y: e.screenY, burbuja: e.target.closest("[data-burbuja]")?.dataset.burbuja };
  });
  window.addEventListener("mousemove", (e) => {
    if (!pulsado || moviendo) return;
    if (Math.abs(e.screenX - pulsado.x) + Math.abs(e.screenY - pulsado.y) < 5) return;
    moviendo = true;
    arrastrada = true;
    // Windows se queda con el ratón mientras arrastra y a veces no avisa al soltar: se suelta ya.
    pulsado = null;
    T.window
      .getCurrentWindow()
      .startDragging()
      .catch(() => {})
      .finally(() => { moviendo = false; });
  });
  window.addEventListener("mouseup", () => {
    if (pulsado?.burbuja && !moviendo) S.tab = pulsado.burbuja;
    pulsado = null;
    moviendo = false;
  });
  // Cuando la persona la arrastró, se guarda dónde quedó (el medio de su borde de arriba).
  let guardarSitio = null;
  T.window.getCurrentWindow().onMoved(() => {
    if (!arrastrada) return;
    clearTimeout(guardarSitio);
    guardarSitio = setTimeout(async () => {
      const w = T.window.getCurrentWindow();
      const [p, t] = await Promise.all([w.outerPosition(), w.outerSize()]);
      guardar("ancla", { x: p.x + t.width / 2, y: p.y });
      arrastrada = false;
    }, 400);
  });
  // Clic fuera de la isla (en cualquier otra ventana): se cierra.
  window.addEventListener("blur", () => cerrarPanel());
  el.addEventListener("click", (e) => {
    if (arrastrada) return; // fue un arrastre, no un clic
    const a = e.target.closest("[data-accion]");
    if (a?.dataset.accion === "pedir") return pedirCodigo();
    if (a?.dataset.accion === "abrir-conectar") return invoke("abrir_atlas", { ruta: S.codigo?.ruta ?? null });
    const c = e.target.closest("[data-cerrar]");
    if (c) return cerrar(c.dataset.cerrar);
    const tab = e.target.closest("[data-tab]");
    if (tab) { S.tab = tab.dataset.tab; return pintar(); }
    const ab = e.target.closest("[data-abrir]");
    if (ab) return invoke("abrir_atlas", { ruta: ab.dataset.abrir });
    if (S.modo === "alerta") { S.modo = "compacta"; S.alertaActual = null; }
    if (!S.conectada) { S.modo = "abierta"; return pintar(); }
    abrir();
  });
  document.addEventListener("keydown", (e) => { if (e.key === "Escape") { S.codigo = null; cerrarPanel(); } });

  // Desde el ícono junto al reloj.
  T.event.listen("silenciar", ({ payload }) => {
    if (payload === "nada") { silencioHasta = 0; }
    else if (S.estado?.config && !S.estado.config.silenciable) { aviso("El Director desactivó el silencio de la isla."); return; }
    else if (payload === "hora") { silencioHasta = Date.now() + 3_600_000; }
    else { const m = new Date(); m.setDate(m.getDate() + 1); m.setHours(7, 0, 0, 0); silencioHasta = m.getTime(); }
    guardar("silencioHasta", silencioHasta);
    S.alertas = [];
    pintar();
  });
  T.event.listen("desconectada", desconectada);
  T.event.listen("centrar", () => {
    try { localStorage.removeItem("ancla"); } catch {}
    ultimoTam = "";
    ajustar();
  });

  // ── Arranque ──
  (async () => {
    S.conectada = await invoke("estado_conexion").catch(() => false);
    pintar();
    await invoke("mostrar_isla").catch(() => {});
    if (S.conectada) cargar();
    setInterval(revisarReloj, 30_000);
  })();
})();
