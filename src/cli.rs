use crate::dns::{self, Adapter};
use crate::i18n::{self, Strings};
use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};

#[derive(Parser)]
#[command(name = "resolvr", version)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

// La ayuda no va en los atributos derive: se construye en tiempo de ejecución
// con `command(&Strings)` según el idioma detectado. El derive sigue aportando
// la estructura de banderas, subcomandos y argumentos.
#[derive(Subcommand)]
pub enum Command {
    Show {
        #[arg(short, long)]
        all: bool,
    },
    Adapters,
    Profiles,
    Set {
        primary: String,
        secondary: Option<String>,
        #[arg(short = 'i', long)]
        adapter: Option<String>,
    },
    Reset {
        #[arg(short = 'i', long)]
        adapter: Option<String>,
    },
}

/// Construye el comando clap con los textos de `t` (about de la app, de cada
/// subcomando y la ayuda de cada opción).
pub fn command(t: &Strings) -> clap::Command {
    Cli::command()
        .about(t.cli_about)
        .mut_subcommand("show", |c| c.about(t.cmd_show).mut_arg("all", |a| a.help(t.arg_show_all)))
        .mut_subcommand("adapters", |c| c.about(t.cmd_adapters))
        .mut_subcommand("profiles", |c| c.about(t.cmd_profiles))
        .mut_subcommand("set", |c| {
            c.about(t.cmd_set)
                .mut_arg("primary", |a| a.help(t.arg_set_primary))
                .mut_arg("secondary", |a| a.help(t.arg_set_secondary))
                .mut_arg("adapter", |a| a.help(t.arg_adapter))
        })
        .mut_subcommand("reset", |c| c.about(t.cmd_reset).mut_arg("adapter", |a| a.help(t.arg_adapter)))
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

fn print_adapter(a: &Adapter, t: &Strings) {
    println!("{} [{}] - {}", safe(&a.name), safe(&a.status), safe(&a.description));
    println!("  {} {}", t.mode_prefix, a.mode_label(t));
    let dns: Vec<String> = a.dns.iter().map(|d| safe(d)).collect();
    match dns.as_slice() {
        [] => println!("  {}:  {}", t.h_dns, t.dns_none),
        [p] => println!("  {}:  {} {p}", t.h_dns, t.dns_primary),
        [p, rest @ ..] => println!("  {}:  {} {p}, {} {}", t.h_dns, t.dns_primary, t.dns_secondary, rest.join(", ")),
    }
}

/// Resuelve `--adapter`: nombre exacto (sin distinguir mayúsculas) o índice de
/// interfaz.
///
/// Los nombres de adaptador no son únicos en Windows. Antes se tomaba el
/// primero en silencio, es decir se podía aplicar el DNS al adaptador
/// equivocado; ahora un nombre duplicado es un error que pide el índice.
fn select_target(list: &[Adapter], spec: &str, t: &Strings) -> Result<Adapter, String> {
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
            return Err(i18n::fmt(t.dup_adapters, &[&safe(spec.trim()), &indices.join(" | -i ")]));
        }
        _ => {}
    }
    if let Ok(ix) = spec.trim().parse::<u32>() {
        return list.iter().find(|a| a.if_index == ix).cloned().ok_or_else(|| {
            i18n::fmt(t.no_index_adapter, &[&ix.to_string()])
        });
    }
    Err(i18n::fmt(t.adapter_not_found, &[&safe(spec.trim())]))
}

fn targets(adapter: Option<String>, t: &Strings) -> Result<Vec<Adapter>, String> {
    let all = dns::list_adapters()?;
    match adapter {
        Some(spec) => select_target(&all, &spec, t).map(|a| vec![a]),
        None => {
            let v: Vec<Adapter> = all.into_iter().filter(|a| a.is_up() && a.hardware).collect();
            if v.is_empty() {
                Err(t.no_active_adapters.into())
            } else {
                Ok(v)
            }
        }
    }
}

/// Aplica `op` a cada adaptador, informa de cada resultado y falla si alguno falló.
/// `ok_tpl` es una plantilla con `{0}` para el nombre del adaptador.
fn apply_all(
    adapters: Vec<Adapter>,
    ok_tpl: &str,
    t: &Strings,
    op: impl Fn(u32) -> Result<(), String>,
) -> Result<(), String> {
    let mut failed = 0;
    for a in &adapters {
        match op(a.if_index) {
            Ok(()) => println!("{}", i18n::fmt(ok_tpl, &[&safe(&a.name)])),
            Err(e) => {
                failed += 1;
                eprintln!("{}", i18n::fmt(t.err_on_adapter, &[&safe(&a.name), &e]));
            }
        }
    }
    if failed == 0 {
        Ok(())
    } else {
        Err(i18n::fmt(t.failed_adapters, &[&failed.to_string()]))
    }
}

pub fn run() -> Result<(), String> {
    let t = i18n::lang().strings();
    let cli = Cli::from_arg_matches(&command(t).get_matches()).expect("clap ya validó los argumentos");
    run_with(cli, t)
}

pub fn run_with(cli: Cli, t: &'static Strings) -> Result<(), String> {
    enable_utf8_console();
    match cli.command {
        Command::Show { all } => {
            let list: Vec<Adapter> = dns::list_adapters()?.into_iter().filter(|a| all || (a.is_up() && a.hardware)).collect();
            if list.is_empty() {
                println!("{}", t.no_adapters_show);
            }
            list.iter().for_each(|a| print_adapter(a, t));
        }
        Command::Adapters => {
            let list = dns::list_adapters()?;
            if list.is_empty() {
                println!("{}", t.no_adapters_found);
                return Ok(());
            }
            let w = list.iter().map(|a| safe(&a.name).chars().count()).max().unwrap_or(0).max(8);
            println!("{:<w$}  {:<13} {:<8} {:<18} {}", t.h_name, t.h_status, t.h_kind, t.h_mode, t.h_dns);
            for a in &list {
                let dns: Vec<String> = a.dns.iter().map(|d| safe(d)).collect();
                println!(
                    "{:<w$}  {:<13} {:<8} {:<18} {}",
                    safe(&a.name),
                    safe(&a.status),
                    a.kind_label(t),
                    a.mode_label(t),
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
                (Some(prof), None) => (
                    dns::parse_ip_with(prof.primary, t)?,
                    Some(dns::parse_ip_with(prof.secondary, t)?),
                ),
                (Some(_), Some(_)) => return Err(t.profile_no_secondary.into()),
                (None, _) => (
                    dns::parse_ip_with(&primary, t)?,
                    secondary.as_deref().map(|s| dns::parse_ip_with(s, t)).transpose()?,
                ),
            };
            if s == Some(p) {
                return Err(t.secondary_equals_primary_cli.into());
            }
            dns::require_admin_with(t)?;
            apply_all(targets(adapter, t)?, t.set_ok, t, |i| dns::set_dns_with(i, p, s, t))?;
        }
        Command::Reset { adapter } => {
            dns::require_admin_with(t)?;
            apply_all(targets(adapter, t)?, t.reset_ok, t, |i| dns::reset_dns_with(i, t))?;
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
        use crate::i18n;
        let list = vec![adapter("Wi-Fi", 7), adapter("Ethernet", 9)];
        assert_eq!(select_target(&list, "wi-fi", &i18n::ES).unwrap().if_index, 7);
        // Un índice desambigua cuando el nombre no alcanza.
        assert_eq!(select_target(&list, " 9 ", &i18n::ES).unwrap().name, "Ethernet");

        let e = select_target(&list, "3", &i18n::ES).unwrap_err();
        assert!(e.contains("índice 3"), "{e}");
        let e = select_target(&list, "nope", &i18n::ES).unwrap_err();
        assert!(e.contains("no encontrado"), "{e}");
    }

    #[test]
    fn select_target_mensajes_en_ingles() {
        use crate::i18n;
        let list = vec![adapter("Wi-Fi", 7), adapter("Ethernet", 9)];
        let e = select_target(&list, "nope", &i18n::EN).unwrap_err();
        assert!(e.contains("not found"), "{e}");
        let e = select_target(&list, "3", &i18n::EN).unwrap_err();
        assert!(e.contains("index 3") && e.contains("'adapters'"), "{e}");
        let dup = vec![adapter("Wi-Fi", 7), adapter("Wi-Fi", 9)];
        let e = select_target(&dup, "Wi-Fi", &i18n::EN).unwrap_err();
        assert!(e.contains("several adapters named 'Wi-Fi'") && e.contains("-i 7 | -i 9"), "{e}");
    }

    #[test]
    fn select_target_rechaza_nombres_duplicados() {
        use crate::i18n;
        // Windows permite dos adaptadores con el mismo nombre: elegir el
        // primero en silencio aplica el DNS al adaptador equivocado.
        let list = vec![adapter("Wi-Fi", 7), adapter("Wi-Fi", 9)];
        let e = select_target(&list, "Wi-Fi", &i18n::ES).unwrap_err();
        assert!(e.contains("varios"), "{e}");
        assert!(e.contains('7') && e.contains('9'), "{e}");
    }

    #[test]
    fn la_ayuda_de_la_cli_sale_en_ambos_idiomas() {
        use crate::i18n;
        for (t, about, set_about) in [
            (&i18n::ES, i18n::ES.cli_about, i18n::ES.cmd_set),
            (&i18n::EN, i18n::EN.cli_about, i18n::EN.cmd_set),
        ] {
            let cmd = command(t);
            assert_eq!(cmd.get_about().map(|a| a.to_string()), Some(about.to_string()));
            let set = cmd.find_subcommand("set").expect("subcomando set");
            assert_eq!(set.get_about().map(|a| a.to_string()), Some(set_about.to_string()));
            let adapter_help = set
                .get_arguments()
                .find(|a| a.get_id() == "adapter")
                .and_then(|a| a.get_help().map(|h| h.to_string()));
            assert_eq!(adapter_help, Some(t.arg_adapter.to_string()));
        }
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
