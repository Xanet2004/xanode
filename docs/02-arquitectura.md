# 02 · Arquitectura del sistema

## Principios

ADR-025 establishes future independent logical memory scopes for global user, assistant, project and story/universe data. A scope can own multiple conversations; sharing across scopes requires explicit Core authorization. Private roleplay, character knowledge, world state and event history default to isolation. Keep original history separate from derived context, prefer a single logical database with enforced scope keys and use physical separation only when justified. v0.1.0 creates one personal workspace and retains stable conversation/message identities for this evolution.

ADR-027 updates storage for v0.4.0: the DS925+ runs one network PostgreSQL database with pgvector for verified archival and historical retrieval. Core owns the offline SQLite database, embeddings, write journal, workspace policy and synchronization over authenticated TLS. The NAS performs no inference. Earlier diagrams and NAS share descriptions are historical; no mounted filesystem is required.

Approved direction (F00-08): Rust/Axum Core, native Rust/egui desktop for Windows and Linux subject to desktop acceptance, React/TypeScript browser, React/Tauri 2 Android subject to real-device acceptance, SQLite, interchangeable Strata/Ollama-compatible providers, and specialized Rust/Python workers on demand. The retained Tauri desktop is the fallback until egui acceptance. All clients use the same Core API and have independent lifecycles.

Hermes Agent is a primary reuse reference and optional isolated Python worker. Core owns security, credentials, memory, workspace isolation, persistent writes and jobs. Evaluate direct reuse, bounded adapters, selective MIT source reuse, necessary behavior reimplementation or independent components in each applicable ticket. No unrestricted execution before ADR-023 isolation and policy verification.

Monolito modular de Rust como autoridad (Core), cliente independiente y workers especializados fuera de proceso cuando aporten aislamiento o acceso a bibliotecas. El cliente no llama directamente a motores o bases de datos. El sistema es personal, no un clúster activo-activo: solo un Core tiene autoridad de escritura sobre un conjunto de datos. Los procesos locales se comunican en loopback o IPC; conexiones remotas via LAN/VPN autenticada. No asumir Red fiable.

```mermaid
flowchart TD
  D[Cliente escritorio / web] --> C
  A[Cliente Android] --> C
  C[Core Rust / API]
  C --> M[Conversaciones y memoria]
  C --> P[Política y permisos]
  C --> S[Scheduler y eventos]
  C --> R[Router de trabajos]
  M --> L[SQLite + FTS + vectores local]
  M --> N[NAS: archivo y snapshots]
  R --> W[Worker inferencia local / remoto]
  R --> V[Worker audio / visión / embeddings]
  R --> I[Worker ComfyUI]
  P --> E[Device Agent local / remoto]
  S --> G[Google / búsqueda / avisos opt-in]
  S --> H[Módulos externos futuros]
```

## Componentes y ownership

| Componente | Responsable de | No debe |
|---|---|---|
| Core | Identidad, autorización, conversaciones, routing, políticas, jobs, DB, auditoría, API | Ejecutar arbitrariamente shell de LLM o cargar modelos pesados como parte de su memoria habitual |
| Client | UI, entrada, micrófono, dispositivos, estado de streaming, reproducción, confirmaciones, caché limitada | Acceder a DB del Core, interpretar mensajes LLM como permisos o requerir modelo propio |
| Worker | Tarea especializada, capacidades, progreso, cancelación, límites y resultado | Escribir directamente en memoria, modificar políticas o conectarse a herramientas privadas |
| Device Agent | Herramientas autorizadas sobre un host, ficheros/procesos/GUI, verificación local de permisos | Escalar privilegios o ejecutar órdenes fuera del ámbito concedido |
| Storage | Persistencia local, archivo, manifiestos, backups y verificación | Inferencia en el NAS o archivo de DB viva por SMB |
| Módulo | Capabilities, herramientas, esquema de datos, eventos y vistas declaradas | Bypassear autorización o acceder directamente a otras memorias |

### Componentes internos del Core

- API Axum/Tokio: REST JSON, SSE, WS; validación y auth en middleware, límites de tamaño/timeouts.
- Conversation service: turnos, ramas/regeneración, adjuntos por ID, estado parcial; contexto y prompt versionados.
- Inference gateway: trait de proveedor + adaptadores, perfiles por tarea, negociación de capacidades, normalizador streaming, cancelación, métricas.
- Memory service: hechos, resúmenes, recuperación híbrida, scope, procedencia, extracción diferida.
- Tool registry y policy engine: contratos tipados, registro de autorizaciones, confirmaciones y dispatch.
- Device/worker registry: dispositivos emparejados, capabilities, estado, heartbeats, trabajos y reconciliación.
- Scheduler: jobs durables, ventanas/zonas horarias, deduplicación, prioridades, outbox, notificadores.
- Storage service: DB writer, object store, cuotas, archivo, snapshots y migraciones.
- Observabilidad: métricas agregadas y logs estructurados redactados; trazas por request/job; nunca prompts por defecto.
- Module registry: módulos compilados/integraciones explícitas en v1; cargar plugins arbitrarios es posterior y requeriría sandbox/signatura.

### Planned shared state and execution (ADR-030 to ADR-032)

- v0.8.1 extends existing project tasks into a scoped shared plan/task service with stable IDs, parent/dependency links, revisioned state and an ordered factual event stream. Application modules use the same service; providers and workers propose tasks and return evidence through the broker. The Core checks authorization, limits, dependency completion, cancellation and records interrupted work. GPU job reservations and scheduled execution extend this contract in later milestones.
- v0.8.2 reconstructs context from authorized source versions, recent messages, durable task checkpoints and relevant evidence within the effective provider budget. Compact derivative output while retaining original records and verified receipts. Preserve progress and blockers across provider switches; Git checkpoints require explicit policy authorization. v0.8.3 adds actual repository change evidence, reviewed diffs and authorized Git controls to the shared task/runtime service.
- A voice session uses a client-owned microphone and audio playback, Core-owned authentication/session/cancellation and replaceable local STT/VAD/TTS workers. Voice profile IDs can later be referenced by narrative characters. Audio is ephemeral unless an explicit transcript retention option is selected.
- Narrative modules use scoped event history and validated per-character knowledge projections; the story director proposes events and the Core records approved canonical changes. The media scheduler uses the same durable job/attempt infrastructure and scoped asset references, with manual/on-demand generation first and resource coordination across providers.
- The assistant scheduler consumes permitted connector events and confirmed tasks, with bounded retries, dedupe and outbox delivery; it shares execution and progress contracts with coding and narrative. Client views display actual status, source evidence and authorized actions, with no GUI-specific authority.
## Topologías

| Topología | Core | Inferencia | Cliente | Persistencia |
|---|---|---|---|---|
| Ahora | Portátil Windows | Strata local; Ollama opcional | Mismo equipo | SSD; snapshots NAS cuando VPN disponible |
| Cliente remoto | Portátil | Portátil | Arch / web / Android | Igual; no duplicar DB |
| Trabajo remoto | Portátil | GTX 1660 si compatible; modelo ligero o ComfyUI apropiado | Varios | Igual |
| Cambio de anfitrión | Nuevo Linux o PC | Worker local/remoto | Cualquier cliente | Backup/restauración con escritor único |
| A futuro | Equipo siempre encendido | Nodos GPU dedicados | Móvil/desktop | SSD del Core + NAS |

El PC de casa no es un prerrequisito. Ni la suma de VRAM ni el offload entre España y Suecia se intentan: despachar tareas completas a un worker es mucho más robusto que pasar activaciones entre GPUs vía WAN. NAS no ejecuta LLM, visión, STT ni TTS; tampoco se instala un servicio de DB en él por defecto.

## Comunicaciones y latencia

- REST para CRUD y comandos; SSE para texto en streaming y estado de una petición; WebSocket autenticado para eventos bidireccionales, control/confirmación y heartbeats.
- WebRTC para audio full duplex (Opus donde sea viable); fallback WS audio en prototipo/LAN si WebRTC no está listo. No enviar WAV enteros para simular una llamada.
- Worker remoto inicia conexión autenticada hacia Core (o transporte mutuamente autenticado acordado en LAN/VPN). No publicar el puerto de Strata/ComfyUI al exterior; worker puentea solo acciones permitidas. Rutas alternativas si NAT/VPN no permite conexión directa. No asumir que VPN está activa.
- Limitar mensajes grandes: adjuntos por upload resumible cuando haga falta, miniaturas, streaming de resultados; no insertar archivos multimedia en eventos de control.
- Cancelación propagada por request_id/job_id. Backpressure con colas acotadas; descartar audio/salida obsoletos. Reintento de lectura idempotente; una escritura sensible no se reintenta a ciegas.
- Cliente conserva IDs y último cursor de eventos; al reconectar pide estado autoritativo y no duplica turnos. Las notificaciones y el estado de cola se recuperan por ID.
- No establecer certificados inseguros por defecto para hacer funcionar WebRTC: TLS confiable o túnel autenticado y pruebas de origen/permisos de micrófono.

## Flujo: chat y memoria

```mermaid
sequenceDiagram
  participant U as Cliente
  participant C as Core
  participant M as Memoria
  participant L as Proveedor
  U->>C: turno + workspace + perfil
  C->>C: autorización y presupuesto
  C->>L: contexto mínimo + herramientas aprobadas
  alt respuesta directa
    L-->>C: tokens
  else necesita recordar
    L-->>C: memory.search(query, scope)
    C->>M: búsqueda autorizada
    M-->>C: fragmentos + procedencia
    C->>L: contexto + resultado
    L-->>C: tokens
  end
  C-->>U: SSE y estado final
  C->>M: persistir turno; cola opcional de extracción
```

Proveedor sin tools: heurística conservadora (pregunta explícita de pasado/proyecto/documento), selección manual o prompt estructurado probado con validación; nunca permitir que JSON no verificado ejecute acciones. No insertar un router LLM extra en cada turno. Pedir memoria por comando explícito siempre disponible.

## Flujo: trabajo GPU

```mermaid
stateDiagram-v2
  [*] --> Queued
  Queued --> Reserved: capacidad y permiso
  Reserved --> Running: recursos listos
  Running --> Succeeded
  Running --> Failed
  Running --> CancelRequested
  CancelRequested --> Cancelled
  CancelRequested --> Succeeded: finalizó antes de cancelar
  Queued --> Cancelled
  Reserved --> Failed
  Running --> Unknown: worker desconectado
  Unknown --> Succeeded: reconciliación
  Unknown --> Failed: confirmado
```

- El Core registra trabajos durables con ID/idempotencia y propietario. Workers informan GPU/RAM/disco, motores y perfiles disponibles; telemetría es orientativa, no reserva garantizada.
- Per GPU, empezar con **un trabajo pesado a la vez**, reserva por perfil y margen configurable. Verificar memoria efectiva; no depender solo de un cálculo nominal de VRAM. En portátil híbrido no asumir que la iGPU sirve para el modelo.
- Prioridad: interacción/llamada > tareas iniciadas por usuario > automatizaciones > extracción/indexado de fondo, con aging y control de hambre. Si un trabajo GPU no es preemptible, informar tiempo/estado y dejar cancelación.
- Antes de ComfyUI: terminar/cancelar turno, guardar contexto, parar/descargar modelo mediante adaptador, comprobar VRAM liberada, running. Al finalizar, liberar ComfyUI, comprobar y recargar LLM cuando se necesite. No matar procesos ajenos, no suponer que la descarga es instantánea.
- Mientras no haya LLM: progreso determinista; seguir capturando audio solo si autorizado; fallback a worker remoto o CPU **si previamente habilitado y funcional**, nunca enviar automáticamente a cloud. Informar si chat queda en espera.
- Los perfiles de modelos almacenan contexto, quant, RAM/VRAM observada, capacidades, calidad, ruta local y licencia; no copiar pesos a Git. Contexto 16K del Strata instalado es una configuración inicial, no una API universal.
- Evitar recargar cada pocas frases: histéresis/idle timeout configurables y cache; liberar según demanda. Windows y Linux tienen mecanismos de proceso distintos.

## Contratos de módulos

Cada módulo declara id/version, capabilities, dependencias, esquema/migración de sus tablas, herramientas tipadas, eventos emitidos/consumidos, scopes y vistas. El Core autoriza antes de pasar datos. Un módulo no comparte datos por tener acceso a la misma DB. Las métricas se aíslan por scope. En v1, registrar módulos de forma estática o explícita, no descarga/ejecución dinámica de código.

Ejemplo módulo fitness: `fitness.log_workout` emite `workout.completed`; scheduler puede evaluar un recordatorio sin acceder a recuerdos privados. El asistente solo sabe los registros que el usuario autoriza a compartir.

## Despliegue multiplataforma

- Rutas de datos con API de directorios de aplicación (no constantes C:\Users ni /home). Separar configuración, cache, datos, binarios y modelos; serializar IDs y rutas relativas a raíces autorizadas, nunca rutas de otro equipo.
- Run Core as an independent binary process with optional web server. Clients discover/connect to Core and may close independently. User-service installation remains in 0.2; avoid elevated privileges.
- Python workers aíslan entornos con uv/venv y lock; arrancar cuando se pidan. No instalar intérprete/modelos en cliente puro.
- Desktop uses egui's native renderer with a Tauri fallback during acceptance. Validate Linux/Wayland, accessibility, file dialogs and feature-specific media integration. Android Tauri uses the system WebView and requires device, permission and lifecycle acceptance in its own milestone.
- Android es cliente, no maestro por defecto; SDK nativo Kotlin para push/servicios permitidos si plugins no cubren la necesidad, probar segundo plano/Doze y permisos. Web/PWA fallback sin prometer las mismas capacidades.
- Migrar Core: detener escrituras, snapshot verificado, exportar configuración sin secretos en claro, restaurar en nuevo host, validar esquema y reparear/revocar. No abrir el mismo archivo DB desde dos hosts.
- Evitar contenedores obligatorios para GPU de Windows. Opcional Docker para pruebas/servicios específicos cuando aporte valor; no usarlo como única forma de ejecutar el sistema.
