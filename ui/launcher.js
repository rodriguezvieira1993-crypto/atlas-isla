// D21 LAUNCHER (0.2.0): el inicio de D21. Todo pedido a ATLAS pasa por la parte
// nativa; aquí se dibuja y se guardan las preferencias de esta computadora (las comparte con la isla).
(() => {
  const T = window.__TAURI__;
  const invoke = T.core.invoke;
  const $ = (id) => document.getElementById(id);
  const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const guardado = (k, d) => { try { return JSON.parse(localStorage.getItem(k)) ?? d; } catch { return d; } };
  const guardar = (k, v) => { try { localStorage.setItem(k, JSON.stringify(v)); } catch {} };
  const toast = (t) => { $("toast").textContent = t; $("toast").classList.add("ver"); setTimeout(() => $("toast").classList.remove("ver"), 2600); };
  $("logo-d21").setAttribute("d", "M776.3 446.0C771.1 591.8 684.1 718.5 559.8 780.3C513.5 803.3 461.8 817.3 407.5 819.9C386.8 821.0 366.4 820.4 346.5 818.3C295.8 812.8 259.3 766.1 268.1 715.9C268.2 715.3 268.3 714.7 268.5 714.1C275.1 678.6 303.8 652.0 338.0 645.6C346.2 644.2 354.8 643.8 363.4 644.8C372.7 645.8 382.2 646.4 391.9 646.2C502.9 644.3 595.4 555.6 601.9 444.8C609.1 321.3 511.4 218.7 389.6 217.9C269.9 217.1 173.9 317.2 173.9 436.8L173.9 718.8C173.9 730.4 171.7 741.5 167.5 751.7C153.9 785.1 120.1 808.2 81.3 805.8C35.0 802.9 -0.3 762.8 -0.3 716.3L-0.3 43.6L388.1 43.6C401.6 43.6 414.9 44.3 428.0 45.7C542.5 57.3 642.2 118.7 705.2 207.9C710.2 214.9 714.9 222.1 719.4 229.5L719.4 229.5C717.6 239.4 716.7 249.5 716.7 259.4C716.7 304.5 731.4 340.0 769.1 356.4C769.9 360.4 770.6 364.5 771.3 368.6C775.5 393.6 777.2 419.5 776.3 446.0Z M1333.2 244.4C1295.7 305.9 1236.1 361.2 1103.1 382.8C1131.8 355.7 1127.6 313.5 1125.8 294.9C1120.5 240.1 1088.7 203.8 1027.9 203.8C899.7 203.8 966.0 360.2 838.9 360.2L838.1 360.2C815.5 360.1 797.0 356.5 782.1 349.9C743.6 333.2 728.6 297.0 728.6 251.1C728.6 245.9 728.9 240.7 729.3 235.6L729.3 235.6C729.8 230.5 730.5 225.5 731.4 220.6L731.4 220.5C749.3 122.5 853.2 28.2 1034.7 28.2C1249.2 28.2 1320.7 132.8 1333.2 244.4Z M1794.2 824.3C1788.0 831.4 1780.0 837.0 1771.0 840.4C1764.8 842.6 1758.2 843.9 1751.2 843.9L1260.7 843.9L824.0 845.7C776.8 845.7 744.4 817.5 732.9 781.8C729.8 772.4 728.3 762.4 728.3 752.3C728.3 682.4 745.2 646.5 952.2 502.4L1059.1 428.2C1066.9 422.7 1074.0 417.4 1080.4 412.3C1085.4 408.2 1090.1 404.2 1094.4 400.2C1232.4 385.1 1304.4 323.2 1341.9 261.8C1342.9 270.2 1343.5 278.8 1343.8 287.3C1344.0 291.9 1344.1 296.4 1344.1 301.0C1344.1 395.5 1290.3 481.3 1233.7 533.4L1075.7 666.3L1590.3 666.3L1590.3 665.9C1654.1 699.3 1742.1 754.2 1794.2 824.3Z M1818.3 122.0L1818.3 709.5C1818.3 717.1 1817.9 724.3 1816.9 731.0L1816.9 773.9C1816.9 788.2 1811.6 801.3 1802.9 811.3C1750.8 741.2 1662.8 686.3 1599.0 652.9L1599.0 359.3L1484.1 359.3C1430.8 359.3 1405.3 332.8 1405.3 283.8C1405.3 229.5 1423.4 214.6 1508.5 199.8C1573.5 188.0 1606.5 158.2 1634.1 119.9C1668.2 73.1 1689.5 47.5 1732.1 47.5C1786.3 47.5 1818.3 70.9 1818.3 122.0Z");

  const G = {
    atlas: '<path d="M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20z"/><path d="M2 12h20M12 2a15 15 0 0 1 0 20M12 2a15 15 0 0 0 0 20"/>',
    isla: '<rect x="5" y="3" width="14" height="5" rx="2.5"/><path d="M4 21h16M8 14h8"/>',
    chat: '<path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/><path d="M8 9h8M8 13h5"/>',
    sin: '<path d="M1 1l22 22M16.7 11.1A10.9 10.9 0 0 1 19 12.6M5 12.6a10.9 10.9 0 0 1 5.2-2.5M8.5 16.1a5 5 0 0 1 7 0M12 20h.01"/>',
    lienzo: '<rect x="3" y="3" width="18" height="13" rx="1.5"/><path d="M12 16v5M8 21l4-5 4 5"/><path d="M7 12l3-3 2 2 3-4 2 3"/>',
    VectorCraft: '<path d="M12 19l7-7 3 3-7 7z"/><path d="M18 13l-1.5-7.5L2 2l3.5 14.5L13 18z"/><circle cx="11" cy="11" r="2"/>',
    LightCraft: '<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/>',
    FilmCraft: '<rect x="2" y="4" width="20" height="16" rx="2"/><path d="M7 4v16M17 4v16M2 9h5M2 15h5M17 9h5M17 15h5"/>',
    EffectCraft: '<path d="M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8z"/><path d="M19 15l.8 2.2L22 18l-2.2.8L19 21l-.8-2.2L16 18l2.2-.8z"/>',
    FigCraft: '<rect x="3" y="3" width="18" height="18" rx="2"/><path d="M3 9h18M9 21V9"/>',
  };
  const DESC = { VectorCraft: "Como Illustrator", LightCraft: "Como Lightroom", FilmCraft: "Como Premiere", EffectCraft: "Como After Effects", FigCraft: "Como Figma" };
  const AZUL = {
    atlas: "linear-gradient(135deg,#2e4ed7,#081ea5)", isla: "linear-gradient(135deg,#567fe9,#1836c4)", chat: "linear-gradient(135deg,#253784,#0a1238)", sin: "linear-gradient(135deg,#516c9f,#1c2d69)",
    lienzo: "linear-gradient(135deg,#2e4ed7,#0b2a8a)", VectorCraft: "linear-gradient(135deg,#6b9afc,#2e4ed7)", LightCraft: "linear-gradient(135deg,#8fb2fa,#3157a1)",
    FilmCraft: "linear-gradient(135deg,#314394,#121f5c)", EffectCraft: "linear-gradient(135deg,#4271b2,#1c2d69)", FigCraft: "linear-gradient(135deg,#2f76b7,#0f2d66)",
  };
  const CARGOS = { director: "Director", pm: "PM", asesor_comercial: "Asesora comercial", creador_contenido: "Creador de contenido", disenador: "Diseñador", filmaker: "Filmaker", fotografo: "Fotógrafo", trafficker: "Trafficker" };

  let conectada = false;
  let persona = null; // { nombre, cargo, tareas, aprobaciones, programas }
  let programas = [];
  // Qué programas ve cada cargo lo decide el Director en ATLAS (Admin › Isla de escritorio) y llega
  // en `programas` de /api/isla/estado. Sin conectar solo sale ATLAS: todavía no se sabe quién es.
  // Si ATLAS no manda la lista (versión vieja), se muestran todos como antes.
  function ve(id) {
    if (!conectada) return false;
    const p = persona?.programas;
    return Array.isArray(p) ? p.includes(id.toLowerCase()) : true;
  }
  // Los programas D21: nuestras copias (se publican solas los domingos; las instala el launcher).
  // `ver` = su id en «Programas del launcher» de ATLAS; `reemplaza` = el programa original que tapa
  // cuando ya hay versión publicada (hasta entonces sigue la tarjeta del original).
  const D21 = [
    { id: "lienzo", ver: "lienzo", n: "D21 Lienzo", s: "Como Photoshop, con Laura", glifo: "lienzo",
      d: "Fotos y piezas por capas como en Photoshop, con tus pendientes de ATLAS y Laura adentro. Se pone al día cada domingo." },
    { id: "filmcraft", ver: "FilmCraft", n: "D21 Montaje", s: "Como Premiere, con Laura", glifo: "FilmCraft", reemplaza: "FilmCraft",
      d: "Videos y reels como en Premiere, con tus pendientes de ATLAS y Laura adentro. Se pone al día cada domingo." },
  ];
  const d21 = {}; // id → { instalado: {version, etiqueta, fecha} | null, nueva: {…} | null }
  const d21Pct = {}; // id → descarga en curso (0-100)
  // El Lienzo sale siempre que se pudo revisar; los demás, solo cuando ya tienen versión publicada.
  const d21Listo = (a) => { const e = d21[a.id]; return !!e && (a.id === "lienzo" || !!e.instalado || !!e.nueva); };
  const d21Visibles = () => D21.filter((a) => d21Listo(a) && ve(a.ver));
  // Programas originales tapados por su copia D21.
  const tapados = () => new Set(D21.filter((a) => a.reemplaza && d21Listo(a)).map((a) => a.reemplaza));
  function d21Info(a) {
    const e = d21[a.id];
    if (!e) return null;
    const i = e.instalado, n = e.nueva;
    const pct = d21Pct[a.id];
    const bajando = pct !== undefined;
    return {
      accion: `d21:${a.id}:` + (bajando ? "esperar" : !i || n ? "instalar" : "abrir"),
      btn: bajando ? `Bajando ${pct}%` : !i ? "Instalar" : n ? "Actualizar" : `Abrir ${a.n}`,
      est: bajando ? `${pct}%` : !i ? "Instalar" : n ? "Actualizar" : "v" + i.version,
      sub: bajando ? "Bajando…" : !i ? "Sin instalar" : `Versión ${i.version} · ${i.fecha}` + (n ? " · hay una nueva" : ""),
      apagada: !i,
    };
  }

  // ── Portada que rota ──
  // Solo programas (decisión 2026-12-02): ATLAS —que trae la isla y el chat por dentro— y los de
  // diseño. Nada de «Todo D21», la isla o el chat como destacados sueltos.
  const DESC_LARGA = {
    VectorCraft: "Logos, íconos y formas en vector, como en Illustrator.",
    LightCraft: "Revelado y color de fotos, como en Lightroom.",
    FilmCraft: "Edición de video y reels, como en Premiere.",
    EffectCraft: "Animación y efectos de movimiento, como en After Effects.",
    FigCraft: "Pantallas, mockups y prototipos, como en Figma.",
  };
  function destacados() {
    const r = persona;
    const atlas = {
      etq: "TU ESPACIO DE TRABAJO", t: "ATLAS",
      d: "Las cuentas, la grilla, el CRM y tu Agenda en su propia ventana.",
      incluye: r?.cargo === "director" ? ["La isla", "Pregúntale a ATLAS"] : ["La isla"],
      img: "img/atlas.jpg", contener: true, btn: "Abrir ATLAS", accion: "atlas",
      sub: r ? `${r.tareas} tareas · ${r.aprobaciones} por aprobar` : "Tu espacio de trabajo",
    };
    const sinCopia = tapados();
    const diseno = programas.filter((p) => ve(p.nombre) && !sinCopia.has(p.nombre))
      .sort((a, b) => Number(b.instalado) - Number(a.instalado))
      .map((p) => ({
        etq: "PROGRAMA DE DISEÑO", t: p.nombre, d: DESC_LARGA[p.nombre] ?? DESC[p.nombre] ?? "", id: p.nombre,
        btn: p.instalado ? `Abrir ${p.nombre}` : "Instalar", accion: p.instalado ? "abrir:" + p.nombre : "instalar:" + p.nombre,
        sub: p.instalado ? (p.version ? "Versión " + p.version : "Instalado") : "Sin instalar",
      }));
    const propios = d21Visibles().map((a) => {
      const l = d21Info(a);
      return { etq: "PROGRAMA DE DISEÑO · D21", t: a.n, id: a.glifo, d21: a.id, d: a.d, btn: l.btn, accion: l.accion, sub: l.sub };
    });
    return [atlas, ...propios, ...diseno];
  }
  let actual = 0, temp = null;
  function portada(i) {
    const ds = destacados();
    actual = i % ds.length;
    const d = ds[actual];
    // Con foto (ATLAS) o con el ícono del programa sobre su azul.
    $("hFondo").style.backgroundImage = d.img ? `url(${d.img})` : AZUL[d.id];
    $("hImg").style.backgroundImage = d.img ? `url(${d.img})` : "";
    $("hImg").className = "img" + (d.contener ? " contener" : "") + (d.img ? "" : " glifo");
    $("hImg").style.backgroundPosition = d.pos ?? "";
    $("hImg").innerHTML = d.img ? "" : `<svg viewBox="0 0 24 24">${G[d.id] ?? ""}</svg>`;
    const incluye = d.incluye ? `<div class="incluye"><span>Incluye</span>${d.incluye.map((x) => `<i>${esc(x)}</i>`).join("")}</div>` : "";
    $("hInfo").innerHTML = `<span class="etq">${d.etq}</span><h2>${esc(d.t)}</h2><p>${esc(d.d)}</p>${incluye}<div class="acc"><button class="btn p" data-accion="${esc(d.accion)}"><svg viewBox="0 0 24 24"><path d="M5 3l14 9-14 9z"/></svg>${esc(d.btn)}</button><span style="color:var(--t2);font-size:13px">${esc(d.sub)}</span></div>`;
    $("lista").innerHTML = ds.map((x, k) => {
      const mini = x.img
        ? `<span class="mini" style="background-image:url(${x.img});background-position:${x.pos ?? "center"}"></span>`
        : `<span class="mini glifo" style="background:${AZUL[x.id]}"><svg viewBox="0 0 24 24">${G[x.id] ?? ""}</svg></span>`;
      return `<button class="dest${k === actual ? " on" : ""}" data-dest="${k}" role="tab" aria-selected="${k === actual}">${mini}<span><b>${esc(x.t)}</b><small>${esc(x.sub)}</small></span><span class="prog"></span></button>`;
    }).join("");
    clearTimeout(temp);
    temp = setTimeout(() => portada(actual + 1), 7000);
  }
  $("lista").addEventListener("click", (e) => { const b = e.target.closest("[data-dest]"); if (b) portada(+b.dataset.dest); });
  $("hero").addEventListener("mouseenter", () => clearTimeout(temp));
  $("hero").addEventListener("mouseleave", () => { clearTimeout(temp); temp = setTimeout(() => portada(actual + 1), 4000); });

  // ── Tus aplicaciones ──
  function aplicaciones() {
    // La isla y el chat no son programas aparte: vienen con ATLAS (decisión 2026-12-02).
    const propias = [
      { id: "atlas", n: "ATLAS", s: persona?.cargo === "director" ? "Con la isla y el chat" : "Con la isla de tareas", accion: "atlas" },
    ];
    const sinCopia = tapados();
    const laura = programas.filter((p) => ve(p.nombre) && !sinCopia.has(p.nombre)).map((p) => ({ id: p.nombre, n: p.nombre, s: DESC[p.nombre], accion: p.instalado ? "abrir:" + p.nombre : "instalar:" + p.nombre, est: p.instalado ? (p.version ? "v" + p.version : "Instalado") : "Instalar", apagada: !p.instalado }));
    const lz = d21Visibles().map((a) => { const l = d21Info(a); return { id: a.glifo, n: a.n, s: a.s, accion: l.accion, est: l.est, apagada: l.apagada }; });
    const todas = [...propias, ...lz, ...laura];
    $("cuenta").textContent = !conectada ? "Conecta esta computadora para ver tus programas" : todas.length === 1 ? "1 programa" : `${todas.length} programas`;
    $("apps").innerHTML = todas.map((a) => `<button class="tile${a.apagada ? " apagada" : ""}" style="background:${AZUL[a.id]}" data-accion="${esc(a.accion)}">${a.est ? `<span class="est">${esc(a.est)}</span>` : ""}<span class="gl"><svg viewBox="0 0 24 24">${G[a.id]}</svg></span><b>${esc(a.n)}<small>${esc(a.s)}</small></b></button>`).join("");
    bordes();
  }
  // Desvanecer el borde de la fila solo si quedan tarjetas escondidas hacia ese lado.
  function bordes() {
    const c = $("apps");
    c.classList.toggle("izq", c.scrollLeft > 4);
    c.classList.toggle("der", c.scrollLeft + c.clientWidth < c.scrollWidth - 4);
  }
  $("apps").addEventListener("scroll", bordes, { passive: true });
  addEventListener("resize", bordes);

  // ── Acciones ──
  async function hacer(accion) {
    try {
      if (accion === "atlas") return await invoke("abrir_atlas", { ruta: null });
      if (accion === "chat") return await invoke("abrir_chat");
      if (accion === "isla") { guardar("isla-ver", Date.now()); return toast("La isla baja un momento arriba de tu pantalla"); }
      if (accion === "programas") return $("programas").scrollIntoView({ behavior: "smooth" });
      if (accion.startsWith("abrir:")) { await invoke("abrir_programa", { nombre: accion.slice(6) }); return toast(`Abriendo ${accion.slice(6)}…`); }
      if (accion.startsWith("d21:")) {
        const [, id, que] = accion.split(":");
        const a = D21.find((x) => x.id === id);
        if (!a) return;
        if (que === "abrir") { await invoke("d21_abrir", { id }); return toast(`Abriendo ${a.n}…`); }
        if (que === "esperar") return toast(`${a.n} se está bajando`);
        if (que === "instalar") return instalarD21(a);
      }
      if (accion.startsWith("instalar:")) { await invoke("instalar_programa", { nombre: accion.slice(9) }); return toast("Se abrió su página oficial de descargas"); }
    } catch (e) { toast(String(e)); }
  }
  document.addEventListener("click", (e) => {
    const a = e.target.closest("[data-accion]"); if (a) return hacer(a.dataset.accion);
    const m = e.target.closest("[data-mover]"); if (m) return $("apps").scrollBy({ left: +m.dataset.mover * 480, behavior: "smooth" });
    const ir = e.target.closest("[data-ir]");
    if (ir) {
      document.querySelectorAll("[data-ir]").forEach((x) => x.classList.toggle("on", x === ir));
      $(ir.dataset.ir).scrollIntoView({ behavior: "smooth" });
    }
  });

  function pintarD21() { aplicaciones(); portada(actual); }
  async function instalarD21(a) {
    d21Pct[a.id] = 0; pintarD21();
    toast(d21[a.id]?.instalado ? `Actualizando ${a.n}…` : `Instalando ${a.n}…`);
    try {
      const inst = await invoke("d21_instalar", { id: a.id });
      d21[a.id] = { instalado: inst, nueva: null };
      toast(`${a.n} ${inst.version} listo`);
    } catch (e) { toast(String(e)); }
    delete d21Pct[a.id]; pintarD21();
  }
  let d21Revisado = 0;
  async function revisarD21() {
    d21Revisado = Date.now();
    await Promise.all(D21.filter((a) => d21Pct[a.id] === undefined).map(async (a) => {
      try { d21[a.id] = await invoke("d21_estado", { id: a.id }); } catch {}
    }));
    pintarD21();
  }
  T.event.listen("d21_progreso", ({ payload }) => {
    const [id, bajado, total] = payload;
    const pct = total ? Math.min(100, Math.floor((bajado / total) * 100)) : 0;
    if (d21Pct[id] !== undefined && pct !== d21Pct[id]) { d21Pct[id] = pct; aplicaciones(); if (destacados()[actual]?.d21 === id) portada(actual); }
  });
  // Al volver al launcher se revisa si hay versión nueva (como mucho cada 10 minutos).
  addEventListener("focus", () => { if (Date.now() - d21Revisado > 600_000) revisarD21(); });

  // ── Ajustes de la isla (los lee la isla al instante) ──
  function pintarAjustes() {
    const modo = guardado("isla-modo", "oculta");
    document.querySelectorAll("[data-modo]").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.modo === modo)));
    $("pausar").textContent = guardado("isla-pausada", false) ? "Reanudar la isla" : "Pausar la isla";
    $("conectar").hidden = conectada;
    $("desconectar").hidden = !conectada;
  }
  document.querySelectorAll("[data-modo]").forEach((b) => b.addEventListener("click", () => { guardar("isla-modo", b.dataset.modo); pintarAjustes(); portada(actual); }));
  $("verIsla").addEventListener("click", () => hacer("isla"));
  $("centrar").addEventListener("click", () => { try { localStorage.removeItem("ancla"); } catch {} toast("La isla volvió arriba al centro"); });
  $("pausar").addEventListener("click", async () => {
    const pausada = !guardado("isla-pausada", false);
    guardar("isla-pausada", pausada);
    await invoke("mostrar_isla", { visible: !pausada }).catch(() => {});
    pintarAjustes(); aplicaciones();
  });
  $("arranque").addEventListener("click", async () => {
    const v = $("arranque").getAttribute("aria-checked") !== "true";
    const r = await invoke("arranque", { activo: v }).catch(() => v);
    $("arranque").setAttribute("aria-checked", String(r));
  });

  // ── Conexión ──
  let sondeo = null;
  $("conectar").addEventListener("click", async () => {
    try {
      const c = await invoke("pedir_codigo");
      $("codigo").hidden = false;
      $("codigo").textContent = c.codigo;
      await invoke("abrir_atlas", { ruta: c.ruta });
      clearInterval(sondeo);
      sondeo = setInterval(async () => {
        const r = await invoke("revisar_codigo").catch(() => "esperando");
        if (r === "esperando") return;
        clearInterval(sondeo);
        $("codigo").hidden = true;
        if (r === "listo") { guardar("d21-conexion", Date.now()); toast("¡Listo! Esta computadora ya está conectada"); cargarPersona(); }
        else toast("El código venció. Vuelve a intentarlo.");
      }, 3000);
    } catch (e) { toast(String(e)); }
  });
  $("desconectar").addEventListener("click", async () => {
    await invoke("desconectar").catch(() => {});
    guardar("d21-conexion", Date.now());
    persona = null;
    cargarPersona();
  });

  async function cargarPersona() {
    conectada = await invoke("estado_conexion").catch(() => false);
    if (conectada) {
      try {
        const e = await invoke("api_get", { ruta: "/api/isla/estado" });
        persona = { nombre: e.persona?.nombre ?? "", cargo: e.persona?.cargo ?? null, tareas: e.tareas?.length ?? 0, aprobaciones: e.aprobaciones?.total ?? 0, programas: Array.isArray(e.programas) ? e.programas : null };
      } catch (err) {
        if (String(err) === "desconectada") conectada = false;
        persona = guardado("resumen-isla", null);
      }
    }
    $("yo").classList.toggle("ok", conectada);
    $("yoNombre").textContent = conectada ? persona?.nombre || "Conectado" : "Sin conectar";
    $("yoCargo").textContent = conectada ? `${CARGOS[persona?.cargo] ?? "Sin cargo"} · conectado` : "Conecta esta computadora";
    $("av").textContent = conectada && persona?.nombre ? persona.nombre.split(/\s+/).slice(0, 2).map((p) => p[0]).join("").toUpperCase() : "··";
    pintarAjustes(); aplicaciones(); portada(actual);
  }
  window.addEventListener("storage", (e) => { if (e.key === "d21-conexion" || e.key === "resumen-isla") cargarPersona(); });

  // ── Versiones ──
  function mostrarVersion(v) {
    if (!v?.nueva) return;
    $("upd").hidden = false;
    $("updVersion").textContent = v.nueva.version;
    if (v.nueva.notas) $("updNotas").textContent = v.nueva.notas.split("\n")[0].slice(0, 90);
  }
  $("actualizar").addEventListener("click", async () => {
    $("actualizar").disabled = true; $("actualizar").textContent = "Actualizando…"; $("barrita").hidden = false;
    try { await invoke("instalar_version"); } catch (e) { toast(String(e)); $("actualizar").disabled = false; $("actualizar").textContent = "Actualizar ahora"; }
  });
  T.event.listen("version_nueva", ({ payload }) => mostrarVersion({ nueva: payload }));
  T.event.listen("progreso_version", ({ payload }) => {
    const [bajado, total] = payload;
    if (total) $("barrita").firstElementChild.style.width = Math.min(100, (bajado / total) * 100) + "%";
  });

  // ── Arranque ──
  (async () => {
    portada(0);
    invoke("estado_version").then((v) => { $("verActual").textContent = "versión " + v.actual; mostrarVersion(v); }).catch(() => {});
    invoke("arranque", { activo: null }).then((v) => $("arranque").setAttribute("aria-checked", String(v))).catch(() => {});
    invoke("programas").then((p) => { programas = p; aplicaciones(); portada(actual); }).catch(() => {});
    revisarD21();
    await cargarPersona();
  })();
})();
