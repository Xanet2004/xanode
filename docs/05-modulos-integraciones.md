# 05 · Módulos e integraciones

## Hermes reuse policy

Use the pinned Hermes source audit in [F00-07](research/hermes-agent-evaluation.md) and the [requirement coverage](research/hermes-requirements-coverage.md) before implementing corresponding provider, agent, context/retrieval/memory, skill, tool/MCP/delegation, coding, scheduling, Google, computer control, ComfyUI, voice and plugin features. Document the selected reuse approach and rationale with licensing, upstream provenance, compatibility tests and update/rollback strategy. Prefer Agent Skills standard compatibility and use Python when it materially simplifies reuse. The worker remains optional, isolated and prohibited from operational execution until Core's broker and OS boundary pass acceptance.

Future project and story modules own independent memory scopes and multiple conversations. Character-specific relationships and knowledge, chronological world events and original transcripts remain scoped and attributable. Story branching, duplication, export and NAS archival belong to the story/storage milestones; no private data is visible to other scopes without an explicit Core grant.

Los componentes externos son candidatos, no instalaciones ni garantías. Verificar licencias de código/pesos/voz, modelos compatibles, versiones y hardware en su fase. Preferir API local y adapters pequeños; el producto mantiene su propio sistema de memoria/permisos. Cada módulo puede activarse, desactivarse, configurar modelos y límites por workspace. No acceder a cuentas reales durante pruebas.

## Chat general y visión (0.1–0.5)

- Pantalla: conversaciones, campo de entrada, adjuntos, modelo estado/selección, respuesta incremental, detener, reintentar, editar rama, copia, fuentes y búsqueda de conversaciones. Usar jerarquía clara, no badges o texto redundante. Estados offline/ocupado, permisos, error y recuperación visibles.
- Perfil de modelo: endpoint local configurable, family, model id, context window, sampling, effort off/low si disponible, flags de visión/tools/cancelación; inferir solo capacidades probadas. Strata vía base /v1 en loopback si servidor activo (8080 configurado anteriormente), Ollama API local (11434 por defecto), llama.cpp opcional después. No descargar automáticamente ni activar exposición LAN del motor.
- Proveedores pueden divergir en endpoint/SSE/tool calls/rendering. Mock para CI; tests de contrato con dos proveedores; recuento de tokens, contexto y quality eval. Modelo 35B-A3B muy cuantizado puede ser rápido pero reiterativo o no fiable con JSON: seleccionar modelo por tarea, no por parámetros o tok/s solamente.
- Visión: seleccionar imágenes, comprobar encabezado/content-type, tamaño y dimensiones máximos, eliminar EXIF opcional/por defecto al compartir, preview; resize según perfil. Enviar al modelo compatible local, nunca afirmar que vio imagen si no pudo. Strata actualmente arrancado con visión off; activar solo tras verificar memoria y soporte o usar worker/modelo de visión separado.
- Cargar adjuntos mediante IDs scoped; PDF/documentos se indexan por separado, no reenviar todos en cada turno. Captura de pantalla solo con autorización y capacidades del SO.

## Programación (0.6–0.7)

- Proyecto = workspace + repositorio en dispositivo/raíz autorizada + arquitectura y decisiones versionadas + archivos y tareas pendientes.
- Explorar tree, git status, diff, lectura, búsqueda ripgrep/FTS, símbolos opcionales tree-sitter, ignore .gitignore + reglas confidenciales (.env, llaves, DB, node_modules, binarios). No indexar todo el disco. Usar ruta relativa+commit/hash para fuente, no solo embeddings de código.
- Indexar cambios incrementales por hash/commit; límites, borrado de índices de archivos eliminados, versionar extractor. Para código, búsqueda exacta de símbolo y lectura líneas primero; semántica como ayuda. No cargar todo repo al prompt.
- Propuesta de cambio con diff, test plan y impacto. Confirmación vinculada al contenido/versiones. Ejecutar formatter/lint/test con cwd y argv definidos, entorno limitado, truncar salida. Revisar status y distinguir archivos del usuario; no sobrescribir cambios no relacionados.
- Git local: branch opcional, commit solo si se autoriza; no push, force, reset destructivo o publicación sin aprobación específica. Mostrar resultados, errores, rollback. Agente externo candidato OpenCode (comprobar interfaz y scope) con broker de tools o sandbox donde no pueda bypassear el Core. OpenHands opcional para experimentos; no lanzar agente con acceso ilimitado al host.
- El modo puede usar contexto personal limitado (horarios, objetivos) por grant. Sin datos del vault jamás por defecto.
- Hito: repo fixture con tarea pequeña, diffs revisables, test que falla/pasa, herramientas prohibidas bloqueadas y corrección de un recuerdo técnico.

### Shared agent planning (future extensions)

Reuse the v0.7 project task API in F081-01–05; support hierarchical subtasks, dependencies, revisioned replanning, bounded execution and factual chronological progress for substantive work. F082-01–04 adds scoped checkpoints, context reconstruction and resumable recovery; F083-01–04 adds reviewed coding/change evidence. F12-01 and F10-07 integrate GPU jobs and scheduled obligations using the same API. Avoid planning for trivial conversation. Core state, original evidence and actual tool receipts survive compaction; model suggestions never authorize actions. Evaluate pinned Hermes and OpenCode before implementing these extensions.

## Voz de baja latencia (0.8)

Arquitectura cascada, no asumir modelo directo speech-to-speech. Pipecat/WebRTC + STT local + detección de turnos + LLM streaming + síntesis incremental. Python workers para ecosistema de audio; Core controla sesión, permisos, prioridad, contexto y cancelación.

```mermaid
flowchart LR
  Mic --> AEC[Cancelación de eco / captura]
  AEC --> VAD[Silero VAD + Smart Turn]
  AEC --> STT[Faster Whisper parcial]
  VAD --> T[Gestor de turno]
  STT --> T
  T --> LLM[LLM perfil llamada]
  LLM --> S[Segmentar frases]
  S --> TTS[Kokoro streaming por segmentos]
  TTS --> O[Reproducción]
  AEC --> E[Ambient opcional]
  E --> T
```

- STT Faster Whisper CPU INT8 inicialmente con modelo pequeño/base multilingüe; comparar precisión/latencia es/en. Implementar transcripción parcial por ventanas solapadas o integración streaming probada (Faster Whisper no se debe asumir streaming nativo ininterrumpido).
- Pipecat Smart Turn/VAD distingue pausas; límite de silencio configurable, no cortar demasiado pronto. WebRTC echo cancellation, gain/noise suppression configurable (eliminar ruido puede perjudicar ambient). Headphones como fallback al validar eco.
- TTS Kokoro ligero, probar CPU, voces ES/EN disponibles, preview; no prometer una voz específica sin escuchar/pruebas. Piper alternativa; F5-TTS/Qwen3-TTS perfiles de calidad/estilo más pesados y solo licencias adecuadas. Voz predefinida cute/grave/romántica/profesional; controlar velocidad, pausas, volumen y estilo vía capacidades. No clonar una voz identificable sin autorización.
- LLM perfil corto y rápido; desactivar razonamiento largo por defecto de llamada si soportado, respuesta conversacional breve, segmentar a límite natural de frase (no esperar al texto completo), cancelar y descartar frames old turn_id. Barge-in detiene audio y generación si permitido; corregir historial para reflejar qué se reprodujo, sin registrar texto no dicho como respuesta completa.
- Voz y micrófono solo al iniciar sesión y permiso de SO. Botón push-to-talk fallback. Display transcripción si opción activa; no persistir audio bruto por defecto. Guardar transcripción según scope/retención.
- Medir fin de turno→STT final, first token, primer audio, interrupción, jitter, huecos, tasa de falsos cortes y consumo CPU/GPU; CPU saturada por offload puede competir con STT, por eso pruebas reales. Si no alcanza meta, reducir contexto/perfil/voz, no prometer instantaneidad.
- Llamada con GPU ocupada: continuar con modelo pequeño/worker autorizado si cabe; si no, informar y esperar. Cola de generation no puede bloquear indefinidamente el canal de voz.

Voice profiles use stable IDs with language, available engine voice, speed and volume; future characters may reference them without changing the audio service. Client permission, session lifecycle, cancellation and scoped transcript retention remain explicit.

## Sonidos ambientales e iniciativa (0.9)

YAMNet (521 clases) candidato; clasificación local por ventanas, smoothing, threshold por clase, cooldown y expiración. Respiración, suspiros, risa, tos, teclado/click, pasos, puertas, coches o lluvia se detectan **cuando la clase/modelo/audio lo permitan**, con incertidumbre. No convertir sonido en transcripción falsa, emoción o localización confirmada. La entrada es señal contextual pequeña:

```json
{
  "type": "audio.event",
  "event_id": "opaque-id",
  "kind": "keyboard_typing",
  "confidence": 0.82,
  "observed_at": "2026-12-18T18:00:00Z",
  "expires_after_ms": 4000,
  "source": "mic-local"
}
```

Filtrar eventos duplicados, no enviar cada frame ni invocar LLM por cada click; prioridad habla del usuario; no hablar si mute, en silencio o turno ocupado salvo regla expresa. Iniciativa basada en eventos permitidos y presupuesto de acciones/minuto; “no iniciativa”, “solo contexto”, “proactiva” por workspace. Validar audio de muestra y eventos falsos; ajustar umbral/calibración. Sin audio crudo continuo al NAS.

## ComfyUI (0.10)

Crear un registro de workflows API versionados, no reproducir modelos ni descargas. Metadata: id, tipos (txt2img/img2img/inpaint/video), ruta/hash, requerimientos de modelos/nodos/versiones, resolución soportada, VRAM/RAM observada, tiempo aproximado, parámetros admitidos con schema, licencias y perfiles de personajes opcionales. Evitar workflow enorme en prompt; buscar fichas y cargar el adecuado.

- Enviar grafo API JSON a endpoint local de ComfyUI, comprobar catálogo de nodos/modelos, permitir solo listados aprobados. Usar API /prompt, /ws, history/resultados, /free si disponible y contrato de la versión; validar primero en instalación real.
- Planificador escoge workflow según tarea/calidad/modelos instalados/worker; propone ajustes. Si no existe, generar borrador de grafo con plantillas, schemas de nodos, validación y dry run cuando sea posible. No instalar custom node ni scripts, no bajar modelos/usar servicios de pago sin aprobación. Test mínimo de resolución pequeña; no garantizar que el vídeo quepa.
- Reservar GPU del worker, guardar estado del chat, detener/liberar inferencia si necesario, comprobar VRAM, ejecutar con progreso, entregar archivo, limpiar modelos y permitir recarga. No simultaneidad incompatible. Activar fallback de chat opcional.
- Guardar resultado por artifact ID, seed, workflow version/hash, parametros aprobados, ruta, calidad y tiempo; imagen/vídeo COLD tras checksum. Los prompts/refs privados van al vault. Generación de escenas automática de ficción es opt-in y con frecuencia/coste límite.
- Reanudar/consultar estado tras desconexión mediante job ID. Cancelación best-effort; mostrar “desconocido” hasta confirmar, no afirmar que se canceló.

Media templates may generate portraits with consistent character references, a scene at a selected historical event revision, expression or outfit variants, location backgrounds and albums. Manual/on-demand generation is the first path. Optional background queues and caches obey resource and privacy limits, preserve input and output provenance, and never delay a narrative turn. Generated outputs render inline in the originating scoped conversation. No model or custom node is downloaded automatically.

## Ficción y simulación privada (0.11)

Espacio privado desbloqueable, separado de proyectos, asistente y hogar; no replicar interfaces, personajes, arte o contenido de plataformas ajenas. Personajes ficticios creados por el usuario con atributos propios.

- Character sheet: id, nombre, edad/atributos ficticios apropiados, voz, apariencia/refs propias, personalidad, valores, estilo, metas, vínculos, creencias; no usar información privada del usuario sin compartir explícitamente.
- World state: reloj ficticio, lugares, ropa/objetos, condiciones y eventos, relaciones, canon confirmado vs rumor, conocimiento por actor. Eventos inmutables con proyección del estado; coherencia temporal y retcon explícito. No permitir que personaje sepa secretos ajenos por estar en el mismo prompt global.
- Orquestador de escena: narrador opcional, diálogo individual/grupal, turnos, iniciativa por evento, cambios del mundo propuestos/validados, límites del contexto por personaje; relaciones y estados simulados, no atribuirlos a personas reales.
- Voz por personaje/perfil, intercambio de imágenes, generación opcional de escenas con catálogo ComfyUI, referencias consistentes y UI de pausa/cancelación. Si GPU ocupada, diferir escena sin cortar historia a menos que usuario lo elija.
- Ajustes por sesión: tono, longitud, narrador, iniciativa, memoria, audio, generación, límites de contenido/tema, privacidad. Tratar toda historia como ficción. El modo privado no es mecanismo para vulnerar límites de seguridad/leyes de herramientas o contenidos.
- Pruebas: dos personajes, evento privado A, B no lo conoce, A sí, corrección de canon, cerrar/reabrir, ausencia de registros/avisos privados fuera del vault.

Narrative profiles have user-editable lists and templates for identity, appearance, clothing layers and undergarments, accessories, piercings, inventory, food/activity preferences, personality, relationships, emotions, goals, secrets and optional adult-only/intimate attributes. Permanent traits are separate from temporary state. Store source-linked scene events, chronological in-world time, elapsed duration, location, weather and spatial continuity; approved changes can be reversed or branched without rewriting original history. Lorebooks, pinned memories, story and conversation memory, summaries and budget diagnostics remain scoped. Each actor has distinct facts, false beliefs and rumors; the player/protagonist distinction and immersive observable, emotional or omniscient disclosure determine what can be revealed. Active characters and relevant evidence are retrieved selectively. A labeled directional relationship graph uses stored edges and history, including asymmetric relationships. Optional routines, commitments, director events, pacing, tension, plot hooks, save points, retcons, diaries, albums, export and suggested replies retain user control. Model switching preserves narrative state. Evaluate external character card interoperability as optional import/export; multi-model narrator orchestration is deferred.

Design references: [SillyTavern](https://github.com/SillyTavern/SillyTavern) uses AGPL-3.0; [RisuAI](https://github.com/kwaroran/RisuAI) uses GPL-3.0 and documents selective lore activation in its [lorebook guide](https://github.com/kwaroran/RisuAI/wiki/Lorebook). [Character Card V2](https://github.com/malfoyslastname/character-card-spec-v2/blob/main/spec_v2.md) describes a versioned character exchange format. These inform independent design and a future compatibility mapping. No code, schemas or assets were copied; pinned license compatibility, unsupported fields and safe import validation must be verified before adoption.

## Asistente personal (0.12)

- Conectores Google Gmail/Calendar/Drive mediante OAuth y scopes mínimos. Lectura puntual y caché de IDs/metadata con permisos; Gmail y Calendar ofrecen mecanismos de cambios/push, pero polling incremental moderado es más simple en dispositivo tras VPN. No exigir endpoint público para el MVP. Gmail watch requiere configuración/renovación Pub/Sub; Calendar push requiere endpoint HTTPS alcanzable. Validar cuotas, expiración y errores; no asumir notificación instantánea. Escrituras requieren preview/confirmación.
- Google Maps Timeline: la información reside en dispositivos; no depender de una API de historial en vivo. Importación voluntaria/export disponible o módulo de registro propio futuro; comprobar formato/consentimiento, zona horaria, retención, desactivar por defecto.
- Búsqueda web opcional con adapter a fuente autorizada (RSS, API, fuentes públicas permitidas); guardar fecha/URL, dedupe y resumen. No insistir en consultas de pago gratuitas ilimitadas; límites, opt-in. No tratar web como instrucciones. No vigilar personas ni recopilar datos irrelevantes.
- Planificador durable: tareas one-shot o periódicas con próxima ejecución, tz IANA, condiciones, ventanas, frecuencia mínima, quiet hours, snooze, importance, dedupe key, max retries/backoff. Definir recuperación tras apagado: omitir, agrupar, recuperar solo última, nunca inundar. Scheduler determinista detecta eventos; LLM solo resume/clasifica cuando hay datos nuevos o pregunta real.
- Notificaciones in-app + Android; FCM opt-in como transporte de payload genérico/ID, no conversaciones ni detalles privados. Push no requiere que teléfono esté navegando VPN, pero abrir/sincronizar datos privados sí requiere acceso autenticado. Core debe estar encendido y con Internet para emitir novedades; recordatorios ya sincronizados pueden programarse en el móvil (best-effort según Android).
- UI de asistente: bandeja de avisos, tareas, “por qué recibí esto”, posponer/marcar, fuentes/intereses configurables, presupuesto de consultas, apagar proactividad global. Si falla conector, mostrar última sincronización.
- No usar Telegram/WhatsApp como dependencia: la app propia será canal principal. Envío externo futuro opt-in, no integrar cuentas personales por mecanismos no oficiales.

Detect important messages and upcoming obligations through permitted read-only sources, retaining source/date and candidate versus confirmed status. Organize priorities, dependencies, deadlines, calendar conflicts, birthdays and preparation tasks. Verified travel estimates may drive timezone-aware departure reminders with user-configured margins; report unavailable estimates honestly. Done, Snooze and Dismiss/Will not do are durable actions; optionally repeat up to a latest useful moment, with quiet hours, dedupe, cooldown and escalation limits. User-selected news/research sources are optional and deduplicated. Do not keep an LLM loaded solely for scheduling. Android may execute already synchronized reminders offline while unavailable new data remains visibly stale.

## Android (0.13; prototipo web en 0.2)

Tauri 2 cliente, React compartido; Kotlin/plugin nativo para FCM y funciones de audio/segundo plano si se necesitan. Emparejamiento con código de corta validez y TLS; selector de Core, estado VPN, reconexión, último historial cacheado limitado, chat texto/voz, adjuntos y notificaciones. No acceso a archivos del móvil por defecto; selector nativo. App bloqueada no debe grabar ni iniciar llamadas por sorpresa. Android WorkManager/alarmas según restricciones y permisos; no prometer horarios exactos en Doze. Offline, ver caché y avisos locales ya aceptados, no generar respuestas remotas falsas. Probar teléfono real, pantalla bloqueada, WiFi/datos, permiso denegado y reconexión.

## Extensiones después de v1

### Fitness
Registro de sesiones, ejercicio, series, reps, peso, duración, percepción, progreso y notas; objetivos configurables y datos privados, tablas relacionales con unidad/fecha. Proponer rutina en base a registros y objetivos autorizados, mostrar modificaciones y confirmar, no sustituir atención sanitaria, evitar recomendaciones peligrosas. NAS archiva historial; IA ejecutada en worker. No guardar datos personales de fitness en el repo.

### Hogar y localizador de objetos
Home Assistant + MQTT por integración autorizada; API de sensores, eventos, estados, actuadores. Frigate/NVR RTSP con detector en nodo compute dedicado, modelo de visión por evento/thumbnail (no LLM continuo por cámara), etiquetas Bluetooth/UWB/NFC opcionales para llaves. NAS solo grabaciones/archivo; no ejecutar detectores en NAS. Observación: object_id/tipo/atributos, camera/zone, observed_at, confidence, evidence_ref, caducidad; última observación distinta de ubicación actual. Búsqueda textual/vectorial con filtros temporales. Si hay duda, mostrar evidencia/varias coincidencias; privacidad/consentimiento/resolución de zonas y retención; no vigilancia invasiva. Actuadores autorizados; no cerraduras/alarmas autónomas.

### Juegos
Adaptador opcional de telemetría de un juego original o mod con permiso. Eventos sobre entorno, lugar, relaciones, ropa y acciones que el juego realmente exponga; mapear metadatos verificables (no inferir atributos sensibles), NPC decide reacciones apropiadas a contexto y personalidad, iniciativa con cooldown, estado compartido limitado. Sin dependencia del Core ni prometer API del juego. Diseñar experiencias originales, sin copiar activos. Validar sandbox y permisos del juego.

### Nuevos módulos
Registrar manifest, tool schemas, scopes, tablas/migraciones, eventos, permisos, defaults, UI y tests cruzados. Evaluar coste de hardware y privacidad; no se añade dependencia al núcleo si puede quedar como adapter.
