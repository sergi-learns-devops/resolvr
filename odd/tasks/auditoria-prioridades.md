# Fix audit findings (elevation guard, adapter identity, UI busy state)

Feature branch: `fix/auditoria-prioridades`. Base: `master` @ d513549.

## Specs

- **S1** — User authorization, verbatim: "si, aplica los cambios que priorizas"
- **S2** — Approved priority #1, verbatim from the proposal the user accepted: "#1 (elevación real)". Conexión con el hallazgo 1: `IsUserAnAdmin()` está deprecada y mide membresía de grupo, no elevación. Con token filtrado por UAC puede devolver `true`: el mensaje amable de `require_admin()` nunca aparece (ves el "access denied" crudo de PowerShell) y la GUI nunca muestra el cartel "Sin permisos" ni el botón de reinicio. Fix: `GetTokenInformation(TokenElevation)` o `CheckTokenMembership` sobre el token vinculado.
- **S3** — Approved priority #2/#3, verbatim: "#2/#3 (escritura al adaptador equivocado)". Hallazgo 2: la selección es por posición (`usize`), no por `if_index`; en `apply_custom` se clona el adapter y el `Set-DnsClientServerAddress` corre hasta 30 s después, así que si Windows reusa el índice el DNS se aplica al adaptador equivocado. Hallazgo 3: `self.selected` se muta dentro del mismo loop que evalúa `i == self.selected` para filtrar el desplegable.
- **S4** — Approved priority #5, verbatim: "#5 (UI colgada)". Hallazgo 5: `spawn()` pone `busy = true` y solo un `Event` lo libera; no se guarda `JoinHandle` ni hay `catch_unwind`. Un panic del hilo deja la app con todos los botones deshabilitados y el spinner girando para siempre. Incluye el hallazgo 6 (contabilidad de operaciones en vuelo), que es el mismo mecanismo.
- **S5** — Restricción de regresión (derivada de S2-S4, no requisito nuevo): ningún contrato existente cambia. Se conservan los subcomandos, flags y textos de la CLI (`show`, `show --all`, `adapters`, `profiles`, `set`, `reset`, `-i/--adapter`), las reglas de `parse_ip`, los perfiles y las 5 pruebas actuales. Sin dependencias nuevas: solo APIs de Windows ya linkeadas o `kernel32`/`advapi32`.
- **S6** — Restricción de verificación: el fix de elevación (S2) no se puede probar en esta sesión, porque requiere una sesión **no elevada de un miembro del grupo Administradores**. Lo verificable es que el camino de "sin permisos" se ejerce y que el chequeo no rompe ni cuelga; el caso filtrado queda declarado como no cubierto.

## Tasks

- **T1** → S2, S5 | `src/dns.rs`: reemplazar `IsUserAnAdmin` por `GetTokenInformation(TokenElevation)` sobre el token del proceso. Route: inline. Commit C1. **Hecho** (C1).
- **T2** → S3, S5 | `src/dns.rs`: `verify_target(&[Adapter], if_index, nombre_esperado) -> Result<&Adapter, String>`, pura y testeable, que revalida identidad antes de escribir. Route: inline. Commit C1. **Hecho** (C1).
- **T3** → S3 | `src/gui.rs`: selección por `if_index` (`Option<u32>`) en vez de posición; desplegable y tabla sin mutar el filtro en vuelo. Route: inline. Commit C2. **Hecho** (C1, unidad consolidada).
- **T4** → S4 | `src/gui.rs`: `in_flight: usize` + `busy()`; `catch_unwind` en el hilo con `Event::Failed` para que un panic nunca deje la UI colgada. Route: inline. Commit C2. **Hecho** (C1).
- **T5** → S3 | `src/gui.rs`: el hilo de escritura re-consulta adaptadores y pasa por `verify_target` antes de `set_dns`/`reset_dns`. Route: inline. Commit C2. **Hecho** (C1).
- **T6** → S5, S6 | Suite completa (`cargo test`), `cargo check --all-targets`, `cargo clippy`. Route: inline. Sin commit. **Hecho**: 12/12 tests, check y clippy sin warnings, GUI 6 s sin caerse, `show` exit 0, `reset`/`set` exit 1 con el mensaje amable.
- **T7** → S7 | `src/cli.rs`: `safe()` neutraliza caracteres de control; se aplica en `print_adapter`, tabla de `adapters` y mensajes de `apply_all`. +1 test. **Hecho.**
- **T8** → S8 | `src/cli.rs`: `select_target()` por nombre o índice, duplicados → error con los índices. +2 tests. **Hecho.**
- **T9** → S9 | `src/dns.rs`: link-local en `parse_ip`; README preciso. +1 test. **Hecho.**
- **T10** → S7 | `src/cli.rs`: `enable_utf8_console()` (`SetConsoleOutputCP(65001)` sólo si stdout es consola, vía `GetConsoleMode`). **Hecho, sin prueba automatizable.**
- **T11** → S10 | `src/gui.rs` + README: aviso sobre DNS IPv6 manuales al restaurar. **Hecho.**

- **S7** — Pedido del usuario, verbatim: "sigue con la corrección de errores y vulnerabilidades del código del directorio actual". Aplicado a los hallazgos abiertos: el texto que viene del sistema (nombre, descripción, estado y DNS de adaptador, escritos por el driver) se neutraliza antes de imprimirse, de modo que un carácter de control no llegue crudo a la terminal (#10).
- **S8** — `-i`/`--adapter` acepta nombre exacto o índice de interfaz; dos adaptadores con el mismo nombre producen error que pide el índice, en vez de tomar el primero en silencio (#4).
- **S9** — Se rechaza link-local `169.254.0.0/16` como DNS; el loopback `127.0.0.1` se sigue aceptando a propósito (resolver local) y el README lo dice con precisión (#9).
- **S10** — La GUI avisa que restaurar borra también los DNS IPv6 manuales; el comportamiento del comando no cambia, porque está documentado como contrato (#8).
- **S11** — Restricción de regresión: ninguna de las 12 pruebas previas se modifica; se agregan pruebas nuevas para S7, S8 y S9.

## No se cambia (con motivo)

- **#7** `Manual = [bool]$ns`: distinguir "clave ausente" de "clave vacía" es ambiguo y cambiaría la clasificación del caso común. Queda como limitación conocida.
- **#9 (código)** rechazar loopback: rompería un uso legítimo (Pi-hole/unbound local). Se corrige la documentación, no la regla.
- **#11** parpadeo de consola: arreglarlo requiere segundo binario o relanzador desacoplado; es un cambio de diseño, no un fix.
- **#13** timeout de 30 s por adaptador: es lentitud correcta, no un bug; batchear en un solo script complica el reporte por adaptador.
- **#14** join de hilos lectores en timeout: valor sólo de diagnóstico y sin prueba posible sin alargar la suite.
- **#15** `set_width(available_width())` en `card`: no hay reproducción visual; cambiarlo a ciegas es adivinar.

## Log

- **L1** — Pedido original del usuario, verbatim: "revisa el directorio actual y audita el código en busca de vulnerabilidades o errores/bugs. Muestrame un listado al finalizar donde ver que es lo que has detectado"
- **L2** — Resultado de la auditoría (read-only): 16 hallazgos; 5 de severidad media (#1-#5) y el resto baja. Evidencia: `cargo check --all-targets` sin warnings, `cargo test` 5/5 ok. Delegación no disponible (explorador con error de auth; verificador rechaza auditoría sin `Risk: item N`).
- **L3** — Decisión de prioridad propuesta y aceptada: "#1 (elevación real), #2/#3 (escritura al adaptador equivocado), #5 (UI colgada), después el resto."
- **L4** — Aprobación del usuario, verbatim: "si, aplica los cambios que priorizas"
- **L5** — Clasificación: tarea **grande** por riesgo alto declarado (item 2 guard de permisos, item 4 concurrencia). Ruta: rama `fix/auditoria-prioridades`, tracking ODD, commits por unidad, verificación independiente con `Risk: item 2`.
- **L6** — Evidencia de verificación: `cargo test --offline` → **12/12** ok (6 en `dns`, 5 en `gui`, 1 en `cli`; antes eran 5: 4 en `dns` + 1 en `cli`); `cargo check --all-targets` y `cargo clippy --all-targets` sin error ni warning; `git diff d513549 2c7f785 -- Cargo.toml Cargo.lock src/cli.rs` → 0 líneas, así que S5 se sostiene; `resolv show` exit 0; `resolv reset` y `resolv set 1.1.1.1` en shell no elevado → exit 1 con "Se requieren permisos de administrador..." sin llegar a PowerShell; GUI viva 6 s (`timeout` exit 124).
- **L7** — Unidad consolidada en un solo commit `2c7f785` (276 inserciones, 34 borrados): el código de `gui.rs` depende de `verify_target`, así que un commit intermedio en `dns.rs` habría dejado `dead_code` y no era revisable por separado.
- **L8** — Verificación independiente **no disponible**: los subagentes `gentle-ai-explore` y `gentle-ai-verify` fallan con error de autenticación del proveedor en esta sesión. `gentle-ai-verify` quedó admitido con `Risk: item 2` pero la ejecución falló igual. No se reintentó.
- **L9** — Review nativo RDD: `assess` → `reviewDue: true` (`high_risk`), candidato `base-diff` d513549..2c7f785. `gentle_review_run` **bloqueado por configuración**: `review-risk` no tiene modelo asignado en el routing ("no model is configured for review-risk"). Lineage `review-f118de00d133b2b0`. Requiere que el usuario asigne modelos a `review-risk`, `review-resilience`, `review-reliability`; sin eso no hay review y no se entrega como revisado. `automatic_retry: false`.
- **L10** — S6 sigue sin cubrir: el caso de token filtrado por UAC (miembro de Administradores sin elevar) necesita una sesión real de ese tipo. Lo verificado es que el guard no rompe, no cuelga y se niega correctamente en un shell no elevado.
- **L11** — Pedido del usuario, verbatim: "sigue con la corrección de errores y vulnerabilidades del código del directorio actual". Se reabre la feature para los hallazgos abiertos: S7-S11 y T7-T11.
- **L12** — Evidencia L11: `cargo test --offline` → **16/16** ok (antes 12); `cargo clippy --all-targets` y `cargo build` sin warnings; `resolv adapters` exit 0 con acentos correctos y nombre largo alineado; `resolv show` exit 0. El camino de error de `select_target` con `-i 999` no se pudo observar de punta a punta porque el guard de admin corta antes en un shell no elevado: lo cubre el test unitario.
- **L13** — Diagnóstico de la configuración de agentes (a pedido del usuario, lectura autorizada): `config\gentle-ai\models.json` no existe, `~/.gentle-shell/agent/models-store.json` es `{}`, ningún frontmatter declara `model:` y `settings.json` no trae default. Sesión principal: `nan`/`deepseek-v4-flash`, sin keys estándar en el entorno. Los reviewers fallan por routing ausente (config-invalid, 0 reviewers preparados), no por credencial; `auth.json` no se leyó (bloqueado por política de seguridad).
