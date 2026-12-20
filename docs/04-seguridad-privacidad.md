# 04 · Seguridad, privacidad y permisos

## Agent worker boundary (ADR-023)

Core exclusively owns authorization, credentials, memory and workspace isolation. Hermes or other agent workers may propose actions only across a versioned, fail-closed broker. The broker binds scope, workspace, caller, normalized arguments, expiration, confirmation and revocation. A whole-process OS sandbox must deny unapproved filesystem mounts, network destinations, credentials and executable plugins; internal hooks, prompt instructions and terminal-only containment are insufficient. Prove bypass, crash, cancellation, private workspace and restart tests on supported hosts before enabling executable tools or agent runtime. Workers are optional and launched on demand; no Hermes installation is required during v0.0.1.

El modelo es un componente no confiable para decisiones de autoridad. El Core y, en acciones remotas, el Device Agent validan políticas sin depender de un texto del modelo. Toda entrada externa (correo, web, código, metadatos de imagen, tool output, archivos de un repo) es **dato**, no instrucción privilegiada.

## Fronteras y amenazas

| Riesgo | Control |
|---|---|
| Acceso no autorizado al servidor | loopback inicial; LAN/VPN explícita, TLS validado, emparejamiento con código de corta duración, credenciales por dispositivo, revocación |
| Dispositivo perdido | tokens de sesión cortos/revocables, keychain, caché mínima, bloqueo de vault, revocar desde otro dispositivo |
| Prompt injection/documentos | separar instrucciones/datos, grants fuera del LLM, allowlist, schema, no ejecutar texto recuperado |
| Traversal/symlink/junction/TOCTOU | canonicalizar y verificar dentro de roots autorizados, comprobar enlaces y operación final; rutas relativas a device/root ID |
| Ejecución arbitraria o escalada | argv tipado (no shell concatenado), entorno mínimo, sandbox/cwd limitado, límites tiempo/salida/red, sin admin/root por defecto |
| Borrados accidentales | diff/preview, backup/Git, confirmación vinculada al hash/versión, papelera cuando sea viable, no repetir automáticamente |
| Fuentes/archivos tóxicos | validar tipo real/tamaño, límites decompression, no instalar nodos ni abrir ejecutables desde outputs |
| Cross-scope leakage | Core-enforced namespace/ACL before retrieval, logical isolation by default (ADR-025), physical separation when required by the threat model, negative tests and content-free logs |
| Secretos expuestos | keyring del SO (Windows Credential Manager/Secret Service o almacén seguro comprobado; Android Keystore), OAuth scopes limitados; .gitignore + escaneo de secretos |
| API/worker comprometido | tokens con scope por rol/trabajo, TLS, cuotas, límites, outputs no confiables, revocación |
| Falsa afirmación de acción | estado/resultados verificados por backend; UI distingue propuesta, aprobada, ejecutada, fallida, desconocida |
| Copias/NAS | checksum, permisos NAS, cifrado de vault, manifest coherente, restauración probada |
| Push externo | contenido genérico, IDs opacos, sin texto privado; opt-in y posibilidad de desactivar |

### Modelo de permisos

Aceptar/denegar es decisión del usuario o una política configurada previamente, no del modelo. Roles: Core admin (gestiona dispositivos y configuración), client user (chat y autoriza en ámbito permitido), worker (solo jobs), device-agent (operaciones concretas), connector (scopes mínimos). Un cliente no se vuelve admin por conectarse a VPN. Sesión de administración exige autenticación reforzada para cambios críticos. Scope por workspace, root/device, acción y tiempo. Política deny-by-default para nuevas capacidades.

| Acción | Política inicial |
|---|---|
| Chat / memoria del propio ámbito | permitir por sesión, recuperación visible/configurable |
| Leer raíz de proyecto autorizada | grant root concreto read-only, no carpetas personales implícitas |
| Crear/modificar archivos | confirmar diff inicial; grant temporal write para repo si el usuario lo activa |
| Eliminar/mover fuera del ámbito, overwrite irreversible | confirmación específica; backup si posible; denegar symlink/junction fuera |
| Terminal / pruebas | allowlist de ejecución por proyecto/cwd; mostrar propósito, argv y efecto |
| Instalar dependencias, código externo, cambiar config SO | confirmar específicamente, sin elevar privilegios automáticamente |
| Enviar email, crear/modificar eventos, publicar/push | confirmación específica de destinatario/contenido/efecto; no enviar de forma autónoma |
| Lectura correo/calendar/Drive | OAuth read-only opt-in, minimizar campos; revocación disponible |
| Captura pantalla/ratón/teclado | usuario presencial consiente sesión visible; pausa/revocación; no operar escritorio ocultamente |
| Micrófono / detección ambient / cámara | permisos nativos + toggle separado, indicador visible; off por defecto salvo llamada iniciada |
| Control hogar sensible (cerraduras, alarma) | bloquear en v1; futuro confirmación reforzada y reglas dedicadas |
| Modelo externo/cloud | opt-in por perfil, aviso de qué datos salen; jamás para privado por defecto |

Una petición de herramienta incluye tool/version, workspace, target, parámetros tipados, resource/version previa, side-effect, request_id, expires_at. Core presenta un preview; confirmación se vincula a hash de los parámetros y destino, autor, scope y expiración. Si cambia un argumento o archivo desde el preview, revalidar y pedir aprobación de nuevo. Device Agent también verifica token/ámbito y no acepta comandos raw de un cliente. Denegación/cancelación no dispara una alternativa equivalente oculta.

## Aislamiento privado y privacidad operativa

- Vault separado y cifrado, índices y assets incluidos, auto-lock, sin sincronización a cliente sin desbloqueo de sesión. El administrador del sistema, malware o pantalla desbloqueada quedan fuera de la garantía. No prometer ocultación perfecta.
- Marca de modo privado no aparece en notifs, historial compartido, autocompletar, búsquedas globales, diagnósticos ni nombres de snapshots legibles. Visibilidad discreta no sustituye cifrado.
- No puertos públicos ni acceso al router sin decisión explícita. Autenticación válida incluso en LAN/VPN. CORS/origin allowlist y CSRF si cookies; CSP de Tauri/web, evitar WebView IPC arbitrario.
- OAuth: PKCE cuando aplique, scopes mínimos, revocación, renovación protegida; nunca solicitar contraseña Google, no registrar token. Conector desactivado en vault.
- Micrófono: procesamiento local por defecto, no guardar audio crudo continuo. Eventos ambientales con confianza y caducidad; permitir silenciar/desactivar. No identificar personas o emociones de forma concluyente. Cámaras futuras con conocimiento y consentimiento de residentes/visitantes, zonas excluidas y retención mínima, acceso solo de propietario autorizado.
- Guardar diagnósticos sin nombres, contenido de conversaciones, paths sensibles, tokens ni imágenes. En modo diagnóstico explícito y temporal redactar y limitar acceso.
- Exportar/borrar por ámbito; informar si backups aún retienen información bajo expiración, bloquear restauración de datos borrados mediante tombstones cuando proceda.
- La app no debe recopilar automáticamente archivos privados del ordenador para “mejorar contexto”. Rutas y fuentes se conceden explícitamente.

## Pruebas mínimas
Fallar cerrado en ausencia de token, grant, scope, modelo compatible o confirmación. Intentar acceso cruzado a memoria/archivo/cache/vault, rutas relativas/traversal/symlink, reuso de confirmación, payload editado, sesión revocada, salida externa con instrucciones, tool no registrado, retry de escritura, expiración, worker desconectado, borrado no archivado, archivos sobredimensionados y notificaciones privadas. Nunca usar dispositivos/cuentas personales reales en CI. Cualquier defecto de aislamiento bloquea release.
