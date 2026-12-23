# 03 · Datos, memoria selectiva y almacenamiento NAS

**v0.4.0 storage update ([ADR-027](09-decisiones-riesgos.md#adr-027--network-postgresql-archive-with-offline-sqlite-authority)).** Local SQLite is the Core's offline authoritative store and persistent write journal. Centralized PostgreSQL/pgvector is an independently backed-up network archive, with scoped retrieval and verified revision synchronization. It uses authenticated TLS over LAN or VPN; shared folders, SMB and Synology Drive are not required. Embeddings are generated on Core. The previous share-oriented descriptions below document the historical design.

## Approved scope evolution (ADR-025)

Use one Core-owned local SQLite database with logically partitioned memory scopes by default. A scope is an opaque identity, potentially representing global user memory, personal assistant memory, an individual development project, or an individual story/universe. Multiple conversations may belong to one scope; conversation IDs are never memory scope IDs. The initial personal workspace is the only accessible scope in v0.1.0.

Future access across scopes requires explicit, configurable, revocable grants enforced by Core. Private roleplay is excluded by default from global, assistant and project searches, notifications and logs. Character knowledge and relationships are scoped to a story and character, and structured world state and chronological events have provenance and revision history. Preserve original conversations independently of summaries or retrieval; future branching, duplication, export and archival preserve lineage. NAS stores verified archival objects and coherent snapshots with local cache; never place an active database on NAS. Physical isolation remains an option when a subsequent threat model or encryption requirement justifies it.

v0.1.0 implements only workspace-owned conversations, ordered messages and turn attempts, with stable IDs and versioned SQLite migrations. No memory retrieval, vector indexes, roleplay, sharing, branching or NAS infrastructure are introduced.

v0.3.0 implements workspace-owned memory scope identities, source and revision records, consent-gated candidates, reconstructible FTS5 and E5 vector indexes, selective recall, extractive history summaries and content-free diagnostics. The public scope remains the personal assistant; future grants, project/story UI, encryption and NAS archival remain deferred. See [ADR-026](09-decisiones-riesgos.md) and [memory setup](memory-development.md). Memory deletion removes live records and derived indexed content. Original transcripts remain intact, and prior database pages, WAL and separately managed backups may retain historical bytes until their normal reclamation/retention processes; no forensic erasure guarantee is made.

## Planned continuity and narrative projections (ADR-030/031)

Future task checkpoints are derived records associated with scoped plan, task and attempt IDs. Checkpoints retain dependency revisions, authorized source references, verified tool receipts, progress and remaining work. Context reconstruction must preserve the complete original conversation and source records; compacted model-facing summaries are versioned, replaceable views.

Story workspaces own multiple conversations, story memories and explicitly conversation-scoped memories. Use one scoped relational and vector store under the existing Core/SQLite and PostgreSQL archive contracts. Private vaults require verified encrypted storage, isolated caches and indexes, and no default external access. Each world event has a stable ID, originating message, event order, in-world clock, relevant actors/location and revision. Current scene and character state are projections; approved reversals and branches preserve original lineage. Character belief/knowledge edges distinguish canon, false belief, rumor, secrecy and discovery, and retrieval filters by the active actor and disclosure mode. Original full cards and inactive characters remain in storage without being injected into every prompt.

Media assets are content-addressed, scoped and tied to the originating conversation and historical world/scene revision. Archive verification and deletion rules remain the same. A generated image of a historical scene uses the state at that revision, with workflow version, approved parameters and provenance. Relationship graph data uses typed directional links and versions, and remains independent of image generation.
## Decisiones iniciales

SQLite (relacional + FTS5) en SSD del Core, con extensión sqlite-vec detrás de un trait sustituible. SQLite-vec es pre-1.0: fijar versión, testear filtrado y portabilidad, y mantener vectores reconstruibles. Si falla el prototipo, usar búsqueda por texto + similitud exacta local en un worker o adaptador alternativo. PostgreSQL+pgvector es una sola base de datos con extensión y se evalúa si carga, concurrencia o escala lo justifican; no instalarlo de entrada. NAS solo almacenamiento masivo/backup, sin modelos.

No aplicar datos de producción hasta que haya migraciones y backup comprobado. No guardar secretos en DB ordinaria. La fuente de verdad es SQLite del Core activo; la caché de clientes y los índices son derivados.

## Modelo conceptual (nombres preliminares, no SQL final)

| Entidad | Campos esenciales / propósito |
|---|---|
| user, device, session | identidad local, public id, estado, token hash/credencial, revocación, capabilities |
| workspace | id, kind, nombre, policy_id, private, estado |
| conversation, message | workspace, role, content_ref/texto, parent_message, request_id, timestamp, estado committed/partial/cancelled, modelo |
| artifact | workspace, SHA-256, mime real, size, ubicación hot/cold, estado, dueño, retención |
| memory_item | workspace, tipo (fact, episode, summary, document), texto/ref, fuente, entidad, confidence, valid_from/to, supersedes, estado |
| chunk, embedding | memory_id, hash texto, posición, model_id/version/dimensión, vector, scope; derivado, se puede reindexar |
| memory_edge | relaciones, actores que lo conocen, canon/hipótesis, origen |
| project | workspace, device_id, root autorizado, remote_ref, commit_id, preferencias |
| source_ref | tipo, ID/url/ruta relativa y versión de mensaje/archivo/evento, fragmento y fecha |
| tool_grant, tool_request, audit | device+workspace+tool+scope+expira, parámetros redactados, hash, decisión/resultado |
| worker, job, job_attempt | capacidades, estado, lease, deadlines, idempotency_key, prioridad, refs, error |
| scheduled_task, execution, notification | schedule+timezone, condición, dedupe, last/next run, quiet hours, entrega/lectura/snooze |
| archive_manifest, backup | snapshot, checksum, fecha, tamaños, estado verificado, esquema, ubicación |
| character, world, world_event | separado por private vault; canon, conocimiento, relaciones y reloj ficticio |
| future domain tables | fitness y hogar en ámbitos propios; datos estructurados actuales + eventos históricos |

IDs estables UUID/ULID, hora en UTC + zona IANA (Europe/Madrid, etc.) para planificación; transacciones, constraints, FKs, migrations. No confundir hora ficticia del mundo con reloj real. Paginación y orden estable. Separar hechos actuales de historial; no sobreescribir fechas o fuentes al actualizar un recuerdo.

## Memoria multicapa

1. Contexto inmediato: últimos turnos relevantes y estado de tarea/herramienta.
2. Contexto resumido: resumen versionado, preservando hechos, pendientes y fuentes, no copiar conversación completa en cada prompt.
3. Hechos estructurados: preferencias voluntarias, tareas, relaciones, cantidades y fechas que admiten consultas exactas.
4. Recuerdos episódicos/semánticos: fragmentos indexados, fuente, ámbito y fecha; recuperarlos solo si aportan valor.
5. Documentos/repositorios: chunks y búsqueda textual/semántica por archivo/commit; lectura directa de fragmentos.
6. Archivo: historial completo y binarios en NAS cuando corresponda; índices/metadatos localmente.

### Escritura

El mensaje final se persiste primero. Extracción de recuerdos en cola de baja prioridad, agrupando turnos cuando sea útil; evitar una segunda llamada de LLM para cada saludo. El modelo puede proponer un hecho/episodio estructurado; validar schema, deduplicar hash/entidad, conservar procedencia y distinguir inferencia de hecho explícito. No guardar secretos, audio bruto, información extremadamente sensible sin consentimiento ni atribuir al usuario pensamientos inferidos. El usuario puede fijar, editar, olvidar y consultar qué recuerda el sistema. Las correcciones reemplazan el recuerdo vigente sin perder historial autorizado; borrado debe purgar contenido/índices según política.

### Lectura selectiva

- Inyectar solo contexto inmediato y resumen/estado breve. Incluir descripción de herramienta `memory.search` y ofrecer búsqueda explícita.
- Consultar memoria si la petición alude a hechos anteriores, continuidad, preferencias o proyecto, si falta información referida o si el usuario lo pide. No llamar búsqueda por defecto para cálculos, saludos, reformulación del texto proporcionado o conocimiento general sin contexto personal.
- Modelo capaz de tools: decide proponer consulta; Core valida scope. Modelo no capaz: heurística simple con override del usuario y límites; no ejecutar un router adicional caro en cada turno.
- Dentro del ámbito autorizado, combinar FTS/BM25 (identificadores, nombres, términos) y similitud vectorial (concepto), ranking fusionado (ej. RRF), metadata temporal, relevancia y umbral calibrado. **Filtrar antes de recuperar**, no buscar sobre todos los workspaces y filtrar después.
- Top-k pequeño configurable (inicial 4–8), máximo 1–2 búsquedas normales por turno; permitir más mediante acción deliberada; reranking opcional barato, no obligatorio.
- Devolver snippets con IDs/fechas/fuentes, no toda la conversación; no responder como si no hubiese incertidumbre si la búsqueda no encuentra nada.
- Consultas estructuradas (agenda, último entrenamiento, relación exacta) se resuelven con SQL/servicio y no embedding por conveniencia.
- Embeddings CPU multilingües E5 Small + ONNX candidato (384 dims), misma versión/preprocesado y prefijos query/passage adecuados; probar es/en y corpus del usuario sintético. Reindexar en job cuando cambie el modelo; nunca mezclar dimensiones/modelos en un índice.
- Contexto: contar tokens con tokenizer real si disponible, reserva para salida y tools; recortar y resumir antes de exceder límite efectivo. Si el proveedor rechaza por contexto, reducir contexto una vez de forma explícita o avisar; no confundirlo con falta de VRAM.

Ejemplo inicial con ventana 16K (no rígido): 2K sistema/tools, 5K recientes/resumen, hasta 3K recuperación, 4K salida, 2K margen; ajustar al tokenizer, tarea y perfil (llamada mucho más corta). Pueden ser menos si recursos lo exigen. La ventana efectiva no crece por tener un NAS; mejora la recuperación relevante. Cien mil vectores float32 de 384 dimensiones ocupan ~154 MB de valores sin índices/metadatos/textos; medir tamaño real antes de archivar índices.

### Evaluación de memoria

Crear corpus sintético de 30–50 preguntas con respuestas/ámbitos esperados: hechos antiguos, términos exactos, nombres parecidos, corrección contradictoria, ausencia de dato, saludo, petición de fecha, información privada. Medir llamadas de búsqueda evitadas, recall@k, precisión de fuentes, tokens introducidos, latencia y respuestas inventadas. Criterio inicial: 100% bloqueos de ámbito en suite, al menos 90% de consultas directas de la suite sin búsqueda, ≥80% recall@5 de recuerdos etiquetados como objetivo a ajustar con evidencia; registrar fallos y no prometer precisión universal.

## Workspaces y separación

Base ordinaria: scopes obligatorios en cada servicio y tabla; verificar con tests SQL/índices. Los proyectos tienen sus propias raíces, memoria e índice por repositorio/workspace. El asistente puede compartir datos seleccionados por grant (ej. disponibilidad horaria al módulo de código), no acceso global. Grants con fuente/destino, tipo, finalidad, expiración y auditoría; revocar bloquea accesos futuros, explicar que no elimina automáticamente copias previas autorizadas.

Private simulation: logically isolated data and retrieval/index partitions by default, with physical separation if the security or encryption requirements justify it under ADR-025. Verify encryption at rest, rate-limited PIN/unlock and an OS-protected key; lock automatically and exclude private activity or notifications from normal views. Never share private text, embeddings, thumbnails, logs, unprotected backups or device cache by default. Encryption covers the database, indexes, attachments, temporary data and backups. Evaluate established encrypted storage such as SQLCipher with a recovery test before release. A PIN is insufficient as a strong encryption key. An OS administrator or malware in an unlocked session can exceed the boundary; document that limitation. Never commit a recovery key.

## HOT / WARM / COLD

| Nivel | Contenido | Política |
|---|---|---|
| RAM HOT | tokens en curso, estado de sesión, audio temporal, recursos de modelo | acotado, limpiar en cierre/bloqueo, no registrar bruto por defecto |
| SSD WARM (autoridad) | DB activa, índices, resumen/historial reciente, artefactos en uso, configuración, modelos cargables | cuota cache configurable y reserva disco; proteger pendientes no subidos |
| NAS COLD | blobs por hash, históricos elegibles, snapshots, vídeos/imágenes/documentos | escritura asíncrona, manifiesto, checksum, retención, backups separados |

La DB activa no se abre desde SMB ni se sincroniza con Synology Drive. La SQLite Online Backup API (o mecanismo coherente equivalente comprobado) permite producir snapshot local, luego transferirlo; incluir manifest con schema/version/fecha/hash y cifrado para vault. Archivar objetos via SMB montado por el usuario o adaptador seguro HTTPS/WebDAV compatible; no transmitir credenciales en URLs. Índices chicos se quedan localmente; el NAS no es un servicio de consultas. Configurar ruta NAS (p.ej. share dedicado), cuotas, frecuencia (diaria por defecto cuando encendido y accesible), retención y copia externa separada. Un NAS/RAID no es por sí solo un backup.

### Protocolo de archivo (idempotente)
1. Objeto finalizado, hash/bytes, workspace; registrar pendiente y ruta local.
2. Subir a nombre temporal en NAS. Comprobar tamaño y hash (relectura cuando necesario); finalizar de forma atómica si el backend lo permite.
3. Persistir manifest verificado + local DB transaction/estado archived. Si cae la conexión, mantener copia local y retry con backoff.
4. Solo si confirmado, fuera de uso y no fijado, evict de caché local según LRU + cuota. No eliminar mensajes/índices necesarios ni objetos únicos por reloj.
5. Recuperación: abrir por ID/hash, bajar temporal, verificar tamaño/hash, mover a cache, actualizar last_access. Si no está accesible, responder “archivo archivado no disponible” y dar opción de reintentar. No inventar el contenido.
6. Purga: borrar por política/solicitud, actualizar referencias e índice, registrar tombstone y retención de backups. No eliminar copias de seguridad antiguas sin confirmación y política explícita; informar limitaciones de borrado hasta expiración.

### Copias, recuperación y cambio de host
- Snapshot con coherencia transaccional (incluye datos y manifest, no copiar DB/WAL abierta). Backups con rotación configurable y al menos una copia separada del dispositivo principal. Probar restauración de muestra periódicamente; detectar corrupción/cifrado fallido.
- Migraciones versionadas. Backup antes de schema change que pueda ser irreversible; probar en copia. Export JSON/JSONL para conversaciones/hechos y manifiesto de blobs con schema; no exportar secretos por defecto.
- Cambio Core: bloquear escrituras, vaciar jobs o cancelarlos, snapshot verificado, restaurar en nueva ubicación, probar conversación/recuerdos/workspaces, importar claves por canal seguro, registrar proveedores/rutas de nuevo equipo, rotar identidad si procede. Revocar antiguo Core y nunca usar dos escritores simultáneos.
- Caso offline: trabajar con datos locales, cola de archivo; si SSD bajo, priorizar proteger datos no subidos, pausar generación pesada y ofrecer limpieza segura. No fingir que consultas NAS se han realizado.
