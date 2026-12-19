# 08 · Stack, desarrollo, calidad y Codex

## Stack inicial confirmado como dirección, pendiente de prototipos

| Capa | Elección | Alternativa / condición |
|---|---|---|
| Core | Rust stable; Cargo workspace | No reescribir librerías de ML; Python worker si aporta |
| HTTP/async | Axum, Tokio, tower, serde | Tipos y middleware centralizados, no framework extra |
| DB acceso | rusqlite con SQLite bundled o wrapper elegido en F00/F01 | Revisar compatibilidad de extensión sqlite-vec/SQLCipher antes de elegir; un writer acotado |
| DB/índice | SQLite, FTS5, sqlite-vec versionado | exacta/FTS fallback; Postgres+pgvector solo si justificado |
| Frontend | React, TypeScript, Vite, pnpm | Web fallback, UI compartida, i18n |
| Desktop/mobile | Rust/egui desktop; React/Tauri 2 Android | Shared Core API; Tauri desktop retained during acceptance; validate Android in its milestone |
| Contratos | REST/OpenAPI, SSE, WS; WebRTC para voz | Eventos tipados, tests de versión |
| Logs | tracing JSON/redactado | Métricas locales, no SaaS obligatorio |
| Config/security | TOML/JSON validado + keyring; TLS; hashing seguro tokens | Elegir librerías mantenidas y prueba multi-OS; no criptografía propia |
| Workers | Rust or Python with pinned dependencies | Optional isolated Hermes worker; reuse existing libraries, on-demand lifecycle and bounded adapters |
| Inferencia | Strata, Ollama | llama.cpp después; API local primero |
| Embeddings | multilingual E5 Small + ONNX CPU | modelo ligero compatible según eval |
| Voz | Pipecat/WebRTC, Faster Whisper, Silero VAD/Smart Turn, Kokoro | Whisper.cpp/Piper, voces avanzadas después |
| Ambient | YAMNet | evaluar clases reales y CPU |
| Visión | perfil multimodal de proveedor o worker especializado | elegir tras benchmark 0.5 |
| Media | ComfyUI local existente | adaptar workflow actual; no duplicar modelos |
| Herramientas | registry y policy Rust + MCP adapters | OpenCode opcional en sandbox |
| Scheduler | Core + SQLite/outbox/jobs y temporizador Tokio | APScheduler solo si un worker específico lo necesita; no doble autoridad |
| NAS | adaptador a share SMB/WebDAV seguro + snapshots/blobs | No DB viva ni inferencia |
| Android avisos | FCM opt-in + Kotlin si necesario | avisos in-app/locales; Telegram/WhatsApp no dependencia |
| Hogar futuro | Home Assistant, MQTT, Frigate | inferencia fuera NAS |
| Repo/CI | Git, public GitHub repository (ADR-021), GitHub Actions | Windows/Linux builds; Android at its designated phase |
| Formato/tests | cargo fmt/clippy/test, TS lint/typecheck/test, Python Ruff/pytest | versiones fijadas tras PoCs |

No instalar Kubernetes, Redis, Kafka, microservicios generalizados ni contenedores obligatorios. Core monolito modular con interfaces in-process; workers con aislamiento de proceso especializado. La latencia la domina normalmente la inferencia, precarga y audio, no el lenguaje del API. Rust se elige por bajo overhead y portabilidad; la interfaz y GPU se miden en sus plataformas reales.

## Estructura objetivo (crear carpetas según fase, no todas al inicio)

```text
xanode/
├── AGENTS.md
├── README.md
├── docs/                       # especificaciones, ADR, STATUS, changelog
├── apps/
│   ├── desktop/                # Native egui and retained Tauri fallback
│   ├── web/                    # cliente web de acceso y pruebas
│   └── mobile/                 # empaquetado Tauri Android / Kotlin cuando llegue
├── crates/
│   ├── core/                   # dominio y orquestación
│   ├── server/                 # router y servidor Axum
│   ├── memory/                 # contexto y repositorios
│   ├── permissions/            # policy, grants, audit
│   ├── device-agent/           # ejecución scoped por host
│   ├── inference-manager/      # proveedores y jobs; divide solo si útil
│   └── scheduler/              # jobs y outbox
├── packages/
│   ├── ui/                     # React, estilos, i18n
│   └── api-types/              # generado/schema compartido
├── workers/
│   ├── embeddings/
│   ├── audio/
│   └── vision/
├── modules/                    # activados por versiones, límites de dominio
│   ├── assistant/
│   ├── coding/
│   ├── simulation/
│   ├── media/
│   ├── fitness/
│   └── home/
├── migrations/
├── tests/
│   ├── fixtures/
│   ├── contracts/
│   └── e2e/
├── .github/workflows/
├── Cargo.toml
├── Cargo.lock
├── pnpm-lock.yaml
└── .gitignore
```

In 0.0.1 keep Core/server, native health client, browser, fallback, fixtures and CI small. Do not scaffold workers before their tickets. Use shared API/event contracts, fixtures, i18n and design assets across clients.

Before each relevant implementation ticket, inspect pinned Hermes components and choose direct reuse, optional adapter/worker, selective source adaptation, necessary reimplementation or independent implementation. Record rationale, exact version, required copyright/license notices, dependency review, API and safety tests, update/rollback. Python is permitted for meaningful reuse. Do not fork or port entire modules simply for language uniformity. Keep Agent Skills compatibility where practical. Verify isolated worker execution and Core policy before enabling agent tools.

## Git y estrategia de versiones

- Public repository (ADR-021), with `main` protected once configured (owner review and passing CI when available). First commit: `docs: define Xanode architecture and roadmap`. Keep personal data and model weights out of Git. Use the default SHA-1 Git object format for ecosystem compatibility; passwords and file checksums use the appropriate separate algorithms.
- Use short-lived branches such as `feat/f01-02-provider-interface`, `fix/...` or `docs/...`, and SemVer tags. Use English Conventional Commits consistently (`type(scope): description`, optional scope), for example `feat(chat): stream partial responses`. Use lowercase imperative descriptions and omit tool or authorship attribution footers. Commits, releases and pushes require authorization.
- Cada PR: ticket/objetivo, qué cambia, pruebas y resultados, compatibilidad/impacto de datos, riesgos y captura UI si útil. Un ticket coherente por PR. No mezclar secretos de configuración y documentación.
- Código/config reproducible: commit Cargo.lock / pnpm lock / uv lock de aplicaciones; fijar versiones de runtime/CI al implementar, registrar actualizaciones; pin de acciones a revisiones confiables cuando proceda. Revisar licencias y dependencias; no usar paquetes no comprobados sugeridos por IA.
- Tags solo al cerrar gate, formato `v0.1.0`; prereleases `v0.1.0-rc.1`; CHANGELOG al implementar. Schema migration version independiente. Antes de cambios breaking avisar y documentar recuperación.
- No guardar datos en Synology Drive sincronizando DB viva. El repositorio Git puede tener copia/backup de código separado; archivos versionados por Git, no modelo/historial. Evitar que sync y Git sobrescriban working tree en uso.

## Configuración GitHub (crear nuevo repositorio)

- Owner: tu cuenta personal (o una organización que controles si será colectiva).
- Repository name: `xanode` provisional; nombre puede cambiarse antes de desarrollar.
- Description: `Local-first personal AI platform with modular agents, on-demand memory, voice, private workspaces and distributed inference across your devices.`
- Visibility: **Public** (ADR-021).
- Add README: **Off** para copiar README de este paquete; si marcaste On, clona primero y reemplaza README de ejemplo.
- Add .gitignore: **None** (el paquete trae uno starter).
- Add license: **None** hasta decidir distribución; no usar “sin licencia” como licencia abierta. Si después quieres publicar código original, evaluar MIT/Apache-2.0 y licencias de dependencias/pesos.
- Choose hash algorithm: **SHA-1 (default)** por compatibilidad Git/tooling; elegir SHA-256 solo si has comprobado que GitHub y todos tus clientes actuales soportan ese formato y es requisito. Verificar opción antes de crear porque no se cambia.
- No crear ni publicar automáticamente desde los agentes.

Después de crear repo: clonar con Git en máquina de desarrollo, extraer el contenido del ZIP en la raíz (README/AGENTS/docs/.gitignore, no una carpeta extra), revisar `git status`, primer commit y push manual/autorizado. No copiar el Markdown consolidado si se entrega aparte: la fuente de verdad será el conjunto de docs individuales. Codex abre **ese repositorio** (o local worktree); no depender de subir el chat completo.

## Elección de herramienta de desarrollo

**Codex como principal**: adecuado para iterar sobre archivos reales, Git, pruebas y PRs. Mantener el proyecto y sus instrucciones dentro de Git. No usarlo como modelo obligatorio dentro de Xanode. Los usuarios pueden trabajar en Windows y Linux; si se usa ejecución remota de Codex, validar GPU/audio/GUI en equipo real, no asumir que sandbox remoto dispone de hardware.

**OpenHands**: alternativa/experimento útil para probar un modelo local como agente de código en repo fixture con sandbox; no es necesario para desarrollar Xanode ahora. Los modelos locales muy cuantizados pueden fallar en planificación/tool calling, y el agente añade consumo. Integración futura solo si pasa política/permisos. Tenerlo descargado no es razón para añadir una dependencia.

**Langflow**: prototipado visual rápido de RAG o flujos con modelos, útil para un experimento aislado de memoria; no como runtime fundamental de esta aplicación distribuida. Añade otro proceso, framework y formato de flujos, no resuelve por sí solo Tauri/Rust/permisos/NAS ni baja latencia. No usarlo por defecto.

**OpenCode**: candidato a integrar dentro del módulo Coding, distinto de herramienta de desarrollo principal. Evaluar que sandbox/broker no permita eludir grants.

## Modelos Codex y economía de uso

Recomendación a 18-12-2026 basada en catálogo/guía oficial; disponibilidad y límites varían por picker, plan y versión. No equiparar precios API a consumo de Plus/Codex. ChatGPT y Codex comparten allowance; no prometer multiplicador exacto. Consultar selector y uso de la cuenta.

| Tarea | Modelo recomendado si aparece | Esfuerzo |
|---|---|---|
| Trabajo normal: implementar ticket, test, API, UI | GPT-6.2 Sol | Medium |
| Cambios pequeños, documentación, correcciones localizadas | GPT-6.2 Sol | Low/Light |
| Tareas repetitivas acotadas (tests simples, rename) | GPT-6 Luna o Sol Low | bajo |
| Diseño complejo, API distribuida, concurrencia, migraciones/vault | GPT-6.3 Astra | Medium; High si complejidad real |
| Bug multi-servicio, revisión de seguridad, carrera persistente | GPT-6.3 Astra | High, puntualmente xhigh |
| QA visual y navegación si está disponible | GPT-6.1 Terra o Sol | según tarea |

Usar **Sol Medium como default**. Subir a Astra cuando un problema tenga incertidumbre, afecte límites de seguridad/arquitectura o Sol no resuelva después de investigación concreta; volver a Sol para ejecución de tickets definidos. No usar máximos niveles en todos los cambios. Revisión crítica de seguridad/migración por modelo fuerte puede ahorrar correcciones, pero no sustituye tests. Usar Luna solo para tareas con criterio objetivo y revisar resultados.

### Cómo reducir consumo sin perder calidad
1. Cada conversación/tarea de Codex tiene ticket, objetivo, restricciones y criterios; no pedir “haz toda la fase” ni adjuntar todo el historial.
2. AGENTS.md breve y estable; leer STATUS + sección del roadmap + docs relevantes. Buscar código con paths/rg, no volcar repo entero.
3. Pedir plan breve antes de cambios no triviales; luego ejecutar tests locales de forma incremental, no solicitar auto-revisiones infinitas.
4. Si el mismo error aparece, guardar pasos, log redactado, versiones e hipótesis; cambiar de modelo/esfuerzo una vez con contexto mínimo necesario.
5. Tras ticket, persistir resumen y siguiente paso en STATUS. Nueva sesión para ticket diferente; no dejar conocimiento relevante solo en chat.
6. No activar modelos caros automáticamente dentro de Xanode; perfiles de uso runtime local son independientes de modelos Codex.

### Primer prompt para Codex (después de copiar los archivos)

> Lee AGENTS.md, README.md, docs/STATUS.md y la fase v0.0.1 de docs/07-roadmap.md. Comprueba el estado real del repositorio. Implementa únicamente F00-02 (si F00-01 ya está confirmado), no la plataforma completa: workspace Rust mínimo, servidor Axum /health en loopback, config segura y test automatizado. Consulta docs/02-arquitectura.md y docs/08-desarrollo-calidad.md solo en los apartados pertinentes. Si faltan herramientas o una decisión de plataforma, explica qué necesitas. No instales modelos ni servicios, no hagas push. Ejecuta las pruebas disponibles, registra resultados y límites en STATUS.md y deja el siguiente ticket identificado. Mantén Windows y Linux compatibles.

Plantilla siguiente:

> Ticket [Fxx-nn]. Objetivo: __. Criterios de aceptación: __. Restricciones: fases posteriores fuera de alcance, respetar AGENTS.md y ADRs. Inspecciona estado actual; implementa solo este cambio, prueba y actualiza STATUS. Indica qué no pudiste probar y no afirmes éxito sin evidencia.

## Pruebas y definición de terminado

| Nivel | Herramientas/estrategia |
|---|---|
| Unit | Rust cargo test, TS tests, pytest; query, policies, schemas, parser SSE, dedup/cancel |
| Contrato | mock proveedor Strata/Ollama, API/version, schema tool/event, worker rejoin |
| Integración | temp SQLite, snapshots, archive fake/errores, Core+cliente test, tool fixture |
| E2E | navegador/desktop de prueba; conversación, RAG, permissions, restore y reconexión |
| Rendimiento | fixture deterministic + modelos reales anotados, p50/p95 y cold/warm |
| Seguridad | cross-scope, escalation, path traversal, replay, secrets, private leak, injection |
| Plataformas | CI Windows/Linux sin GPU, pruebas manuales W11 RTX5050 y Linux real; Android device cuando 0.13 |
| UX | navegación teclado, error/cancel/loading/offline, permiso claro, contraste, móvil |

Comandos previstos (ajustar a paquetes realmente creados): `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`; `pnpm lint`, `pnpm typecheck`, `pnpm test`, `pnpm build`; `uv run pytest`, `uv run ruff check` en workers. CI no descarga modelos grandes ni requiere GPU/Google/VPN/NAS/credenciales. Separar tests opt-in hardware/servicios. Secret scan y licencias. Formato y nombres coherentes.

### Métricas base a registrar al probar

- Tiempos: RTT, tiempo de cola, carga modelo frío/caliente, prefill/TTFT, tok/s generación, tiempo total y cancel, STT/turn end/TTS primer audio, interrupción.
- Recursos: RSS de Core y worker, RAM libre, VRAM proceso y total, CPU idle/active, tamaño DB/índice/cache/NAS y ancho de banda. No sumar RAM/VRAM de equipos remotos como memoria local.
- Calidad: casos de recuperación con fuente, no-lookup, exactitud/fallback tool calls, repetición/seguimiento instrucciones, continuidad personaje y eventos sonoros.
- Reproducibilidad: SO, versiones, CPU/GPU/drivers, modelo/quant/context, prompt fixture no personal, paralelo, red, ejecución cold/warm, número muestras. Sin datos sensibles.
- Si no pasa prueba, no declarar cumplido. Mostrar estado y trade-off; no aumentar dependencias ni contexto sin evidencia.

### Desarrollo Windows/Linux
Instalación real por SO al llegar a F00-02/F00-03: Rust stable, Node LTS/pnpm, Git, dependencias Tauri oficiales (Windows WebView2 y build tools, Linux WebKitGTK/compiler/libs según distro); Python solo cuando toque worker. Comprobar requisitos actuales en enlaces oficiales. No ejecutar comandos de administrador ni cambiar distribución en nombre del usuario. Mantener scripts equivalentes o cargo/pnpm multiplataforma. Arch/Wayland requieren validación propia de audio/nativa. Modelos y data dir permanecen fuera del repo.
