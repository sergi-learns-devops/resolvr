# Resolvr

**Español** | [Català](README.ca.md) | [English](README.en.md)

Aplicación para Windows, escrita en Rust, para consultar y cambiar fácilmente los servidores DNS (primario y secundario) de tus adaptadores de red. Incluye interfaz gráfica y línea de comandos en un único ejecutable.

<p align="center">
  <img src="docs/screenshot.png" alt="Interfaz gráfica de Resolvr">
</p>

## Características

- Muestra la configuración DNS actual de cada adaptador (manual o automática por DHCP).
- Permite introducir DNS propios o usar perfiles rápidos: Cloudflare, Google y Quad9.
- Restaura los DNS por defecto (automáticos/DHCP).
- Lista todos los adaptadores del equipo (Wi-Fi, Ethernet, virtuales…).
- Interfaz gráfica con tema claro/oscuro que sigue al de Windows.

## Descargar

Descarga el último ejecutable desde [Releases](https://github.com/sergi-learns-devops/resolvr/releases) (`resolvr-windows-x64.zip`), descomprímelo y ejecuta `resolvr.exe`. No requiere instalación.

> Al no estar firmado, Windows SmartScreen puede avisar de un editor desconocido: elige "Más información" → "Ejecutar de todas formas".

## Requisitos

- Windows 10 u 11.
- [Rust](https://www.rust-lang.org/tools/install) para compilar.
- **Permisos de administrador** para cambiar los DNS. Consultar no los necesita.

## Compilar

```powershell
cargo build --release
```

El ejecutable queda en `target\release\resolvr.exe`.

## Uso

### Interfaz gráfica

Ejecuta `resolvr.exe` sin argumentos. Elige el adaptador, escribe los DNS (o pulsa un perfil) y pulsa **Aplicar DNS**. Si no abriste la app como administrador, usa el botón **Reiniciar como administrador**.

### Terminal

Abre PowerShell **como administrador** para los comandos que modifican la configuración.

| Comando | Descripción |
|---|---|
| `resolvr show` | Muestra los DNS de los adaptadores físicos activos |
| `resolvr show --all` | Incluye adaptadores virtuales y desconectados |
| `resolvr adapters` | Lista todos los adaptadores con estado, tipo, modo y DNS |
| `resolvr profiles` | Lista los perfiles predefinidos |
| `resolvr set <perfil>` | Aplica un perfil: `cloudflare`, `google` o `quad9` |
| `resolvr set <primario> [secundario]` | Aplica DNS manuales (IPv4) |
| `resolvr reset` | Restaura los DNS automáticos (DHCP) |

Todos los comandos que cambian la configuración aceptan `-i`/`--adapter` para elegir un adaptador concreto, por nombre o por índice de interfaz. Si hay dos adaptadores con el mismo nombre, el nombre se rechaza y hay que usar el índice. Sin `-i`, actúan sobre todos los adaptadores físicos activos.

### Ejemplos

```powershell
resolvr show
resolvr set cloudflare
resolvr set 1.1.1.1 1.0.0.1 -i "Wi-Fi"
resolvr reset -i "Ethernet"
```

## Perfiles

| Perfil | Primario | Secundario |
|---|---|---|
| cloudflare | 1.1.1.1 | 1.0.0.1 |
| google | 8.8.8.8 | 8.8.4.4 |
| quad9 | 9.9.9.9 | 149.112.112.112 |

## Notas

- Solo se gestionan DNS IPv4. `reset` devuelve el adaptador a automático, lo que también borra los DNS IPv6 manuales que tuviera.
- Se rechazan direcciones no válidas como DNS (`0.0.0.0`, broadcast, multicast, reservadas y link-local `169.254.0.0/16`) y que el secundario sea igual al primario. El loopback (`127.0.0.1`) se acepta a propósito, para un resolver local.
- El idioma de la interfaz sigue al de Windows: español si Windows está en español e inglés para cualquier otro idioma. Se puede forzar con la variable de entorno `RESOLVR_LANG=es` o `RESOLVR_LANG=en`.
- Internamente usa PowerShell del sistema (ruta absoluta de System32).

## Tests

```powershell
cargo test
```

## Licencia

MIT. Consulta [LICENSE](LICENSE).
