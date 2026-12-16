use crate::dns::{self, Adapter};
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "resolvr", version, about = "Consulta y cambia los DNS de Windows. Sin argumentos abre la interfaz gráfica.")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Muestra la configuración DNS actual
    Show {
        /// Mostrar también adaptadores virtuales/desconectados
        #[arg(short, long)]
        all: bool,
    },
    /// Lista todos los adaptadores de red del equipo (activos o no)
    Adapters,
    /// Lista los perfiles DNS predefinidos
    Profiles,
    /// Establece DNS manualmente o con un perfil (cloudflare, google, quad9)
    Set {
        /// DNS primario (IPv4) o nombre de perfil (ver 'profiles')
        primary: String,
        /// DNS secundario (IPv4, opcional)
        secondary: Option<String>,
        /// Nombre del adaptador (por defecto: todos los adaptadores físicos activos)
        #[arg(short = 'i', long)]
        adapter: Option<String>,
    },
    /// Restaura los DNS por defecto (automáticos/DHCP)
    Reset {
        /// Nombre del adaptador (por defecto: todos los adaptadores físicos activos)
        #[arg(short = 'i', long)]
        adapter: Option<String>,
    },
}

const STD_OUTPUT_HANDLE: u32 = 0xFFFF_FFF5; // (DWORD)-11
const CP_UTF8: u32 = 65001;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetStdHandle(which: u32) -> isize;
    fn GetConsoleMode(handle: isize, mode: *mut u32) -> i32;
    fn SetConsoleOutputCP(cp: u32) -> i32;
}

/// La consola de Windows usa por defecto la code page OEM, pero Rust escribe
/// UTF-8: sin esto los acentos y los guiones largos salen como mojibake.
/// Solo se ajusta cuando stdout es realmente una consola; con una tubería o un
/// archivo el handle no es de consola y no hay code page que cambiar.
fn enable_utf8_console() {
    unsafe {
        let handle = GetStdHandle(STD_OUTPUT_HANDLE);
        let mut mode: u32 = 0;
        if handle != 0 && handle != -1isize && GetConsoleMode(handle, &mut mode) != 0 {
            SetConsoleOutputCP(CP_UTF8);
        }
    }
}

/// Neutraliza caracteres de control en texto que viene del sistema.
///
/// Nombres, descripciones y estados de adaptador los escribe el driver: un
/// adaptador con secuencias ANSI en el nombre podría borrar la pantalla o
/// falsificar mensajes en la terminal del usuario.
fn safe(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_control() {
            out.push_str(&format!("\\u{{{:x}}}", c as u32));
        } else {
            out.push(c);
        }
    }
    out
}

fn print_adapter(a: &Adapter) {
    println!("{} [{}] - {}", safe(&a.name), safe(&a.status), safe(&a.description));
    println!("  Modo: {}", a.mode_label());
    let dns: Vec<String> = a.dns.iter().map(|d| safe(d)).collect();
    match dns.as_slice() {
        [] => println!("  DNS:  (ninguno)"),
        [p] => println!("  DNS:  primario {p}"),
        [p, rest @ ..] => println!("  DNS:  primario {p}, secundario {}", rest.join(", ")),
    }
}

/// Resuelve `--adapter`: nombre exacto (sin distinguir mayúsculas) o índice de
/// interfaz.
///
/// Los nombres de adaptador no son únicos en Windows. Antes se tomaba el
/// primero en silencio, es decir se podía aplicar el DNS al adaptador
/// equivocado; ahora un nombre duplicado es un error que pide el índice.
fn select_target(list: &[Adapter], spec: &str) -> Result<Adapter, String> {
    let wanted = spec.trim().to_lowercase();
    let mut matches = list.iter().filter(|a| a.name.to_lowercase() == wanted);
    match (matches.next(), matches.next()) {
        (Some(a), None) => return Ok(a.clone()),
        (Some(_), Some(_)) => {
            let indices: Vec<String> = list
                .iter()
                .filter(|a| a.name.to_lowercase() == wanted)
                .map(|a| a.if_index.to_string())
                .collect();
            return Err(format!(
                "Hay varios adaptadores llamados '{}'. Usa el índice: -i {}",
                safe(spec.trim()),
                indices.join(" | -i ")
            ));
        }
        _ => {}
    }
    if let Ok(ix) = spec.trim().parse::<u32>() {
        return list
            .iter()
            .find(|a| a.if_index == ix)
            .cloned()
            .ok_or_else(|| format!("No hay ningún adaptador con índice {ix}. Usa 'adapters' para ver la lista."));
    }
    Err(format!("Adaptador '{}' no encontrado. Usa 'adapters' para ver la lista.", safe(spec.trim())))
}

fn targets(adapter: Option<String>) -> Result<Vec<Adapter>, String> {
    let all = dns::list_adapters()?;
    match adapter {
        Some(spec) => select_target(&all, &spec).map(|a| vec![a]),
        None => {
            let v: Vec<Adapter> = all.into_iter().filter(|a| a.is_up() && a.hardware).collect();
            if v.is_empty() {
                Err("No hay adaptadores físicos activos. Indica uno con --adapter.".into())
            } else {
                Ok(v)
            }
        }
    }
}

/// Aplica `op` a cada adaptador, informa de cada resultado y falla si alguno falló.
fn apply_all(adapters: Vec<Adapter>, ok_msg: &str, op: impl Fn(u32) -> Result<(), String>) -> Result<(), String> {
    let mut failed = 0;
    for a in &adapters {
        match op(a.if_index) {
            Ok(()) => println!("{ok_msg} en '{}'.", safe(&a.name)),
            Err(e) => {
                failed += 1;
                eprintln!("Error en '{}': {e}", safe(&a.name));
            }
        }
    }
    if failed == 0 { Ok(()) } else { Err(format!("{failed} adaptador(es) con errores")) }
}

pub fn run(cli: Cli) -> Result<(), String> {
    enable_utf8_console();
    match cli.command {
        Command::Show { all } => {
            let list: Vec<Adapter> = dns::list_adapters()?.into_iter().filter(|a| all || (a.is_up() && a.hardware)).collect();
            if list.is_empty() {
                println!("No hay adaptadores que mostrar (prueba 'show --all' o 'adapters').");
            }
            list.iter().for_each(print_adapter);
        }
        Command::Adapters => {
            let list = dns::list_adapters()?;
            if list.is_empty() {
                println!("No se encontraron adaptadores de red.");
                return Ok(());
            }
            let w = list.iter().map(|a| safe(&a.name).chars().count()).max().unwrap_or(0).max(8);
            println!("{:<w$}  {:<13} {:<8} {:<18} DNS", "Nombre", "Estado", "Tipo", "Modo");
            for a in &list {
                let dns: Vec<String> = a.dns.iter().map(|d| safe(d)).collect();
                println!(
                    "{:<w$}  {:<13} {:<8} {:<18} {}",
                    safe(&a.name),
                    safe(&a.status),
                    a.kind_label(),
                    a.mode_label(),
                    dns.join(", ")
                );
            }
        }
        Command::Profiles => {
            for p in dns::PROFILES {
                println!("{:<11} {} / {}", p.name, p.primary, p.secondary);
            }
        }
        Command::Set { primary, secondary, adapter } => {
            let secondary = secondary.filter(|s| !s.trim().is_empty());
            let (p, s) = match (dns::find_profile(&primary), &secondary) {
                (Some(prof), None) => (dns::parse_ip(prof.primary)?, Some(dns::parse_ip(prof.secondary)?)),
                (Some(_), Some(_)) => return Err("Un perfil no admite DNS secundario adicional.".into()),
                (None, _) => (dns::parse_ip(&primary)?, secondary.as_deref().map(dns::parse_ip).transpose()?),
            };
            if s == Some(p) {
                return Err("El DNS secundario no puede ser igual al primario.".into());
            }
            dns::require_admin()?;
            apply_all(targets(adapter)?, "DNS actualizados", |i| dns::set_dns(i, p, s))?;
        }
        Command::Reset { adapter } => {
            dns::require_admin()?;
            apply_all(targets(adapter)?, "DNS restaurados a automático", dns::reset_dns)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter(name: &str, if_index: u32) -> Adapter {
        Adapter {
            name: name.into(),
            if_index,
            status: "Up".into(),
            description: "desc".into(),
            hardware: true,
            dns: vec![],
            manual: false,
        }
    }

    #[test]
    fn parsea_argumentos() {
        assert!(Cli::try_parse_from(["x", "set", "google"]).is_ok());
        assert!(Cli::try_parse_from(["x", "set", "1.1.1.1", "1.0.0.1", "-i", "Wi-Fi"]).is_ok());
        assert!(Cli::try_parse_from(["x", "reset"]).is_ok());
        assert!(Cli::try_parse_from(["x", "adapters"]).is_ok());
        assert!(Cli::try_parse_from(["x", "set"]).is_err());
    }

    #[test]
    fn select_target_por_nombre_o_por_indice() {
        let list = vec![adapter("Wi-Fi", 7), adapter("Ethernet", 9)];
        assert_eq!(select_target(&list, "wi-fi").unwrap().if_index, 7);
        // Un índice desambigua cuando el nombre no alcanza.
        assert_eq!(select_target(&list, " 9 ").unwrap().name, "Ethernet");

        let e = select_target(&list, "3").unwrap_err();
        assert!(e.contains("índice 3"), "{e}");
        let e = select_target(&list, "nope").unwrap_err();
        assert!(e.contains("no encontrado"), "{e}");
    }

    #[test]
    fn select_target_rechaza_nombres_duplicados() {
        // Windows permite dos adaptadores con el mismo nombre: elegir el
        // primero en silencio aplica el DNS al adaptador equivocado.
        let list = vec![adapter("Wi-Fi", 7), adapter("Wi-Fi", 9)];
        let e = select_target(&list, "Wi-Fi").unwrap_err();
        assert!(e.contains("varios"), "{e}");
        assert!(e.contains('7') && e.contains('9'), "{e}");
    }

    #[test]
    fn nombre_de_la_cli_es_resolvr() {
        use clap::CommandFactory;
        assert_eq!(Cli::command().get_name(), "resolvr");
    }

    #[test]
    fn safe_neutraliza_caracteres_de_control() {
        assert_eq!(safe("Wi-Fi"), "Wi-Fi");
        // Un nombre con escapes ANSI no debe poder manipular la terminal.
        let esc = safe("\u{1b}[2JWi-Fi");
        assert!(!esc.contains('\u{1b}'), "{esc}");
        assert!(esc.contains("\\u{1b}"), "{esc}");
        assert_eq!(safe("a\tb"), "a\\u{9}b");
    }
}
