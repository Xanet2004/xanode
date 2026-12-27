# 01 · Visión, alcance y requisitos

## Usuario, entorno y propósito

La plataforma sirve inicialmente a una sola persona, con varios dispositivos y datos propios. Debe resultar útil con recursos modestos, sin suscripciones obligatorias, y crecer hacia nuevos nodos. Prioridades: continuidad, baja latencia percibida, privacidad, control humano, portabilidad, reducción del despiste y modularidad. No es un servicio multiusuario público ni una réplica de interfaces propietarias.

### Entorno objetivo de partida (datos de planificación; detectar hardware real al arrancar)

| Equipo | Capacidad | Papel inicial |
|---|---|---|
| Portátil actual ASUS V16 | Windows 11, Core 7 240H, RTX 5050 Laptop 8 GB, 16 GB RAM | Core, cliente, inferencia y GPU multimedia por turnos |
| PC doméstico | Arch Linux, i5-9400F, GTX 1660 6 GB, 16 GB RAM | Cliente y worker opcional cuando esté disponible por VPN |
| NAS DS925+ | 4 GB RAM de origen, almacenamiento | Archivo, copias, objetos; **sin modelos ni servicios de inferencia** |
| Teléfono Android | Capacidad variable | Cliente, audio, cámara opcional, avisos |
| Futuro Linux en portátil / PC más potente | Variable | Migración reversible, mismos datos y contratos |

OpenVPN ya es la vía prevista. La disponibilidad del PC remoto no está garantizada (Wake-on-LAN puede fallar). El Core debe funcionar sin NAS ni worker remoto cuando el SSD conserva los datos necesarios.

## Historias de uso

- Chat: preguntar algo breve y obtener respuesta sin buscar recuerdos irrelevantes.
- Recuperación: retomar una conversación semanas después, obtener hechos con referencias y corregir un recuerdo equivocado.
- Proyecto: abrir un repo propio, recuperar decisiones, buscar símbolos, proponer un diff y ejecutar pruebas autorizadas.
- Llamada: escuchar, detectar cuándo termina un turno, hablar con voz elegida, admitir interrupciones y recibir señales ambientales opcionales.
- Ficción privada: continuar una historia y un mundo persistente, cambiar voz, actitud, narrador y personajes; mantener conocimientos distintos por personaje; generar imágenes opcionalmente.
- Multimodal: adjuntar captura y preguntar por ella; pedir una ilustración o un vídeo mediante un workflow local.
- Asistente: recordar un evento, consultar el correo permitido, detectar información relevante y avisar sin abrir el chat.
- Distribuido: conversar desde otro dispositivo, elegir worker disponible, no perder historial al cambiar de ordenador o SO.
- Futuro: registrar entrenamientos; preguntar dónde fue visto un objeto; controlar dispositivos domésticos autorizados; integrar simulaciones o juegos propios/mods permitidos.

## Requisitos funcionales trazables

Prioridad M = imprescindible en su fase; S = debería; O = opcional. La versión indica primera entrega útil; mejorar después no cambia el identificador.

| ID | Prioridad | Requisito | Fase |
|---|---|---|---|
| F-01 | M | Chat con streaming, cancelar, reintentar, historial, selección de modelo por conversación | 0.1 |
| F-02 | M | Adaptadores Strata/OpenAI-compatible y Ollama, endpoint configurable, detección de capacidades y errores | 0.1 |
| F-03 | M | Core independiente del cliente; sesión autenticada, emparejar/revocar dispositivos, funcionamiento LAN/VPN | 0.2 |
| F-04 | S | Registro de workers con heartbeat, capacidades y ejecución remota sin repartir un modelo por WAN | 0.2; ampliar 0.12 |
| F-05 | M | Memoria selectiva: búsqueda explícita solo si se necesita; hechos y resúmenes; procedencia, edición y borrado | 0.3 |
| F-06 | M | Contexto acotado por tokens, historial reciente, resúmenes y resultados de recuperación presupuestados | 0.3 |
| F-07 | M | Workspaces aislados por defecto; compartir fragmentos explícitos, revocables y auditables | 0.4 |
| F-08 | M | Archivo NAS asíncrono, backup coherente, caché, cuotas, restauración y modo degradado sin NAS | 0.4 |
| F-09 | M | Comprensión de imágenes adjuntas con modelo compatible local; errores de tamaño/capacidad | 0.5 |
| F-10 | M | Registro de herramientas con schema, scopes y confirmación; operaciones de archivos, terminal controlada | 0.6 |
| F-11 | S | Device Agent en host autorizado; lectura, cambios diff, acciones GUI bajo permiso, auditoría | 0.6; GUI posterior según SO |
| F-12 | M | Proyecto: repo, archivos, búsqueda/indexado incremental, decisiones, tareas, tests, Git local | 0.7 |
| F-13 | S | Adaptador de agente de código (OpenCode u otro validado), sandboxes y acciones mediadas | 0.7 |
| F-14 | M | Llamada audio streaming, STT, VAD, fin de turno, LLM streaming, TTS streaming, interrupción y cancelación | 0.8 |
| F-15 | M | Voces predefinidas configurables (idioma, timbre, estilo, ritmo); probar voces femeninas/masculinas sin coste obligatorio | 0.8 |
| F-16 | S | Sonidos ambientales como eventos probabilísticos; no confundirlos con habla ni deducir emociones como hechos | 0.13 |
| F-17 | S | Iniciativa limitada, activable, con cooldown, modo silencio y control de frecuencia | 0.13 |
| F-18 | M | Catálogo de workflows ComfyUI, parámetros, cola, progreso, cancelación, imágenes/vídeos locales | 0.12 |
| F-19 | S | Crear workflows nuevos validados; no instalar nodos/modelos sin aprobación explícita | 0.12 |
| F-20 | M | Gestor de GPU/RAM: reservas, descargas, estado ocupado, priorización de llamada, fallback si disponible | 0.12 |
| F-21 | M | Modo privado: personajes, mundo canónico, relaciones, recuerdos individuales, narrador, voz y multimedia opcionales | 0.9/0.9.1 |
| F-22 | M | PIN/bloqueo, cifrado separado y ausencia de pistas privadas en vistas, logs y notificaciones generales | 0.9 (aislamiento base 0.4) |
| F-23 | M | Asistente general: correo/calendario/Drive mediante OAuth y scopes; búsqueda de fuentes, confirmación de escrituras | 0.10 |
| F-24 | M | Planificador persistente, deduplicación, prioridades, horarios, snooze, resúmenes, consultas periódicas configurables | 0.10 |
| F-25 | S | Importación voluntaria de ubicación/historial si está disponible; no presuponer API Google Timeline en vivo | Posterior 0.10 |
| F-26 | M | Android: autenticación, chat, archivos, voz, notificaciones, tareas locales ya sincronizadas | 0.11 |
| F-27 | M | Configuración exportable, restauración, cambio Windows/Linux, migración de Core con escritor único | 1.0 (base 0.4) |
| F-28 | S | Fitness: registros, objetivos, métricas y propuestas de rutinas que el usuario aprueba | 1.x |
| F-29 | S | Hogar: integración Home Assistant/MQTT, estado de dispositivos, permiso para acciones | 1.x |
| F-30 | S | Localización de objetos: última observación con evidencia, visión de cámaras/etiquetas; retención/consentimiento | 1.x |
| F-31 | O | Adaptadores para juegos propios/mods permitidos: telemetría y contexto, reacciones autónomas, permisos, no acoplar Core | 1.x |
| F-32 | M | Panel de gestión de servicios, permisos, modelos, nodos, trabajo, espacio y estado de salud | incremental 0.1–1.0 |
| F-33 | M | Usuario puede desactivar voz, micrófono, ambient, iniciativa, búsqueda, herramientas, automatizaciones y generación por workspace | incremental |
| F-34 | M | Exportación, corrección y borrado coherente de datos propios, incluido índice y copias conforme a retención | 0.4–1.0 |

### Approved product extensions

| ID | Priority | Requirement | Phase |
|---|---|---|---|
| F-35 | M | Shared Core-owned persistent plans and hierarchical tasks for substantial multi-step work; dependencies, revision history, replanning, actual progress, errors, blockers, verified completion, bounded retries/cancellation and a common task/event API across domains. Simple conversation and search bypass planning. | 0.8.1; reuse 0.12–0.10 |
| F-36 | M | Checkpointed agent execution with bounded context reconstruction, selective evidence, tool-result compaction, pause/resume/cancel, restart reconciliation, limits and loop/stall detection. Preserve original sources and transcripts; support narrow local context profiles and measured failure reporting. Budget effective provider limits, system/history/memory/tools/images/output; recover from context, network and model changes without replaying irreversible operations. | 0.8.1 execution limits; 0.8.2 checkpoints/compaction; 1.0 acceptance |
| F-37 | S | Opt-in media workflows for portraits, consistent references, historical scene images, albums, backgrounds, expressions, outfits and other approved assets. Inline scoped media with provenance and reusable parameters; non-blocking generation and configurable cache. | 0.9–0.10/0.12 |
| F-38 | M | Persistent isolated narrative universes, conversation-level and story-level memory, extensible character profiles, scene/chronological state, actor-specific beliefs and disclosure, editable relationships and evidence-linked reversible changes. | 0.9 |
| F-39 | S | Narrative routines, optional director, branching/save points/retcons, export, albums, diaries, optional suggested responses and model switching without loss of state. Optional distributed multi-model orchestration follows the single-Core implementation. | 0.9.1; later extension |
| F-40 | M | Permission-based proactive assistant with provenance-bearing tasks, deadline/agenda/conflict review, verified travel estimates when available, actionable notification decisions, quiet hours, deduplication and offline synchronized reminders. | 0.10–0.11 |
| F-41 | M | Consolidated design/accessibility refinement, scoped permission controls, settings, fixed composer, real activity and task progress, contextual project/story panels, keyboard, screen reader, multilingual and responsive behavior. | 1.0 |
| F-42 | M | Version-aware portable launch, reliable Core/client build and version diagnostics, compatible reuse, authenticated managed idle replacement, safe snapshots/downgrade guard, explicit legacy/remote/conflict handling and independent lifecycle. | 0.8.0; 1.0 distribution |
| F-43 | M | Advanced coding experience using scoped project plans and checkpoints; actual file/Git change evidence, diffs, commands, tests and errors, granular review/revert/authorized commits, preserve unrelated edits, optional isolated agent adapters. | 0.8.3 |

See [requirements traceability](requirements-traceability.md) for implementation and acceptance coverage, including pending physical validation.

F-14/15 also require reusable voice profiles for future characters, explicit microphone consent and optional transcripts. F-16/17 remain conditional, configurable and off by default. These extensions preserve the existing requirements, phase sequence and acceptance gates.
## Requisitos no funcionales y métricas

Los objetivos numéricos son **presupuestos iniciales de diseño**, no benchmarks medidos; medir y ajustar mediante ADR. Separar tiempos de red, cola, prefill, generación, STT/TTS y carga de modelo. No cambiar una meta para ocultar una regresión.

| ID | Requisito / objetivo |
|---|---|
| NF-01 | Windows 11 y Linux x86-64 desde el núcleo; cliente web como fallback; Android validado en 0.11 |
| NF-02 | Local-first sin cuenta cloud requerida para chat, memoria o ComfyUI; cada conector externo opt-in |
| NF-03 | Respuesta en streaming inmediata al recibir tokens; sobrecarga Core/UI local objetivo p95 <150 ms con proveedor simulado, sin contar inferencia |
| NF-04 | Voz objetivo 0,5–2 s hasta primer audio tras fin de turno en conversación breve, modelo caliente y sin herramienta; medir p50/p95 y degradación, no garantizar |
| NF-05 | Barge-in: cortar audio local rápidamente (objetivo <250 ms desde detección); cancelar upstream cuando esté soportado y descartar frames obsoletos |
| NF-06 | Core idle ligero: medir RAM/CPU (objetivo RSS Core <200 MB sin modelos/workers/UI); sin bucles de LLM constantes |
| NF-07 | Capacidad en 8 GB VRAM/16 GB RAM: evitar OOM por co-residencia; presupuesto configurable, no suponer que un modelo 35B y ComfyUI caben juntos |
| NF-08 | Operaciones de red con timeout, respuesta clara y retry limitado; sin NAS/worker, chat local sigue cuando sea posible |
| NF-09 | Persistencia transaccional y restauraciones ensayadas; no perder turnos confirmados ni borrar datos no archivados |
| NF-10 | Privacidad y permisos fuera del modelo; TLS/autenticación, scopes mínimos, aislamiento de información, sin exposición pública |
| NF-11 | API versionada; migraciones hacia adelante, backups previos y exportación neutral; modelos reemplazables |
| NF-12 | Trazabilidad de recuperaciones/acciones, latencia, cola y errores sin guardar contenido sensible por defecto |
| NF-13 | Accesibilidad: teclado, focus, contraste, control de sonido/volumen, estados claros, i18n es/en, responsive |
| NF-14 | Coste: software/modelos de uso permitido sin pago obligatorio, con límites explícitos; electricidad, espacio y conectores opcionales pueden costar |
| NF-15 | Fallo de worker no corrompe historial; jobs idempotentes, reconciliación y cancelación best-effort |
| NF-16 | Resultados de IA probabilísticos: reconocer incertidumbre, hechos con fuentes, no inventar resultados de herramientas ni confirmar acciones inexistentes |

## Fuera de alcance v1

Distribución tensor-parallel de un LLM sobre Internet, entrenamiento de modelos desde cero, servidor multiusuario público, acceso ilimitado al equipo, vigilancia permanente sin consentimiento, clonación de voces de terceros sin permiso, gestión financiera autónoma, decisiones médicas/fitness peligrosas, edición de juego propietario sin autorización, control de cerraduras/alarma en automático, reproducción de diseños ajenos y un sistema de alta disponibilidad activo-activo. No hay promesa de paridad con un asistente comercial en inteligencia, velocidad de llamada o visión.

## Definición de éxito v1

El usuario puede instalar Core y cliente en un ordenador compatible, conectar otro cliente por VPN, conversar y recuperar recuerdos apropiados, aislar workspaces, trabajar sobre un proyecto con permisos, hablar por voz, solicitar imágenes a ComfyUI, recibir avisos y restaurar datos desde copia. Se han probado interrumpir, desconectar, perder un worker, rechazar permisos, recuperar backup y cambiar de SO (o se documenta como bloqueo para declarar 1.0). Cada requisito M tiene prueba manual o automática referenciada en el roadmap.

## Product target order (ADR-035)

Prioritize coding and project delivery, persistent roleplay and proactive personal assistance. All three require bounded, renewable context and permission-controlled durable execution. F-12/13/35/36/43 gate coding. F-21/22/38/39 require isolated narrative state before optional immersion. F-23–26/40 require source-backed scheduling before mobile delivery. Media F-18–20/37 and audio refinements F-14–17 are optional to these workflows. The full acceptance details in the roadmap and prior specifications remain cumulative.
