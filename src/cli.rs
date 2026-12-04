use crate::dns::{self, Adapter};
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "resolv", version, about = "Consulta y cambia los DNS de Windows. Sin argumentos abre la interfaz gráfica.")]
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

fn print_adapter(a: &Adapter) {
    println!("{} [{}] - {}", a.name, a.status, a.description);
    println!("  Modo: {}", a.mode_label());
    match a.dns.as_slice() {
        [] => println!("  DNS:  (ninguno)"),
        [p] => println!("  DNS:  primario {p}"),
        [p, rest @ ..] => println!("  DNS:  primario {p}, secundario {}", rest.join(", ")),
    }
}

fn targets(adapter: Option<String>) -> Result<Vec<Adapter>, String> {
    let all = dns::list_adapters()?;
    match adapter {
        Some(name) => {
            let wanted = name.to_lowercase();
            all.into_iter()
                .find(|a| a.name.to_lowercase() == wanted)
                .map(|a| vec![a])
                .ok_or_else(|| format!("Adaptador '{name}' no encontrado. Usa 'adapters' para ver la lista."))
        }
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
            Ok(()) => println!("{ok_msg} en '{}'.", a.name),
            Err(e) => {
                failed += 1;
                eprintln!("Error en '{}': {e}", a.name);
            }
        }
    }
    if failed == 0 { Ok(()) } else { Err(format!("{failed} adaptador(es) con errores")) }
}

pub fn run(cli: Cli) -> Result<(), String> {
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
            let w = list.iter().map(|a| a.name.chars().count()).max().unwrap_or(0).max(8);
            println!("{:<w$}  {:<13} {:<8} {:<18} DNS", "Nombre", "Estado", "Tipo", "Modo");
            for a in &list {
                println!(
                    "{:<w$}  {:<13} {:<8} {:<18} {}",
                    a.name, a.status, a.kind_label(), a.mode_label(), a.dns.join(", ")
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

    #[test]
    fn parsea_argumentos() {
        assert!(Cli::try_parse_from(["x", "set", "google"]).is_ok());
        assert!(Cli::try_parse_from(["x", "set", "1.1.1.1", "1.0.0.1", "-i", "Wi-Fi"]).is_ok());
        assert!(Cli::try_parse_from(["x", "reset"]).is_ok());
        assert!(Cli::try_parse_from(["x", "adapters"]).is_ok());
        assert!(Cli::try_parse_from(["x", "set"]).is_err());
    }
}
