//! Idioma de la interfaz: detección, override y tablas de cadenas.
//!
//! - La detección usa `GetUserDefaultUILanguage()` (kernel32): si el idioma
//!   primario de la interfaz de Windows es español (`0x0A` en los 10 bits
//!   bajos del LANGID) la aplicación abre en español; cualquier otro idioma,
//!   en inglés.
//! - La variable de entorno `RESOLVR_LANG` (valores `es` o `en`,
//!   insensibles a mayúsculas y con espacios recortados) fuerza el idioma;
//!   cualquier otro valor o su ausencia cae en la detección anterior.
//!
//! Las cadenas viven en tablas inmutables (`&'static Strings`). Los mensajes
//! que dependen de datos en tiempo de ejecución usan marcadores `{0}`, `{1}`,
//! ... que se sustituyen con [`fmt`]: así los helpers puros reciben la tabla
//! como parámetro (deterministas y sin estado global) y solo los puntos de
//! entrada llaman a [`lang`] una vez.

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
}

/// Idioma de la interfaz. Solo existen español e inglés.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Es,
    En,
}

/// Traduce el idioma primario de un LANGID a [`Lang`].
///
/// Los 10 bits bajos codifican el idioma primario: `0x0A` es español.
pub fn from_langid(langid: u16) -> Lang {
    if langid & 0x03FF == 0x0A {
        Lang::Es
    } else {
        Lang::En
    }
}

/// Interpreta el valor de `RESOLVR_LANG`: `es`/`en` (insensible a mayúsculas,
/// con espacios recortados) fuerza el idioma; cualquier otro valor, ninguno.
pub fn parse_override(value: &str) -> Option<Lang> {
    match value.trim().to_lowercase().as_str() {
        "es" => Some(Lang::Es),
        "en" => Some(Lang::En),
        _ => None,
    }
}

fn os_language() -> Lang {
    from_langid(unsafe { GetUserDefaultUILanguage() })
}

/// Idioma con el que arranca la aplicación: `RESOLVR_LANG` si es válido y, si
/// no, el idioma de la interfaz de Windows.
pub fn lang() -> Lang {
    match std::env::var("RESOLVR_LANG").ok().as_deref().and_then(parse_override) {
        Some(l) => l,
        None => os_language(),
    }
}

/// Sustituye los marcadores `{0}`, `{1}`, ... de `template` por los argumentos.
pub fn fmt(template: &str, args: &[&str]) -> String {
    let mut out = template.to_string();
    for (i, arg) in args.iter().enumerate() {
        out = out.replace(&format!("{{{i}}}"), arg);
    }
    out
}

/// Todas las cadenas visibles para el usuario, agrupadas por pantalla.
pub struct Strings {
    // --- Genéricas (main.rs) ---
    pub error_prefix: &'static str,
    pub gui_start_failed: &'static str,

    // --- Etiquetas de adaptador (dns.rs) ---
    pub kind_physical: &'static str,
    pub kind_virtual: &'static str,
    pub mode_manual: &'static str,
    pub mode_auto: &'static str,

    // --- Ayuda de la CLI (clap, cli.rs) ---
    pub cli_about: &'static str,
    pub cmd_show: &'static str,
    pub arg_show_all: &'static str,
    pub cmd_adapters: &'static str,
    pub cmd_profiles: &'static str,
    pub cmd_set: &'static str,
    pub arg_set_primary: &'static str,
    pub arg_set_secondary: &'static str,
    pub arg_adapter: &'static str,
    pub cmd_reset: &'static str,

    // --- Salida de la CLI (cli.rs) ---
    pub no_adapters_show: &'static str,
    pub no_adapters_found: &'static str,
    pub h_name: &'static str,
    pub h_status: &'static str,
    pub h_kind: &'static str,
    pub h_mode: &'static str,
    pub h_dns: &'static str,
    pub mode_prefix: &'static str,
    pub dns_none: &'static str,
    pub dns_primary: &'static str,
    pub dns_secondary: &'static str,
    pub dup_adapters: &'static str,
    pub no_index_adapter: &'static str,
    pub adapter_not_found: &'static str,
    pub no_active_adapters: &'static str,
    pub set_ok: &'static str,
    pub reset_ok: &'static str,
    pub err_on_adapter: &'static str,
    pub failed_adapters: &'static str,
    pub profile_no_secondary: &'static str,
    /// Con punto final, como la usa la CLI.
    pub secondary_equals_primary_cli: &'static str,
    /// Sin punto final, como la usan la GUI y dns.rs.
    pub secondary_equals_primary: &'static str,

    // --- Mensajes de dns.rs ---
    pub system_dir_failed: &'static str,
    pub unknown_ps_error: &'static str,
    pub invalid_system_path: &'static str,
    pub ps_spawn_failed: &'static str,
    pub ps_no_stdout: &'static str,
    pub ps_no_stderr: &'static str,
    pub ps_timeout: &'static str,
    pub ps_wait_failed: &'static str,
    pub unexpected_response: &'static str,
    pub target_gone: &'static str,
    pub target_recycled: &'static str,
    pub invalid_ipv4: &'static str,
    pub unusable_dns_ip: &'static str,
    pub require_admin: &'static str,
    pub relaunch_denied: &'static str,

    // --- GUI (gui.rs) ---
    pub subtitle: &'static str,
    pub admin_warn: &'static str,
    pub btn_relaunch_admin: &'static str,
    pub card_adapter: &'static str,
    pub card_current: &'static str,
    pub card_new: &'static str,
    pub card_all: &'static str,
    pub checkbox_show_all: &'static str,
    pub btn_refresh: &'static str,
    pub lbl_mode: &'static str,
    pub lbl_dns_primary: &'static str,
    pub lbl_dns_secondary: &'static str,
    pub no_adapter_selected: &'static str,
    pub lbl_profiles: &'static str,
    pub btn_apply: &'static str,
    pub btn_reset: &'static str,
    pub requires_admin: &'static str,
    pub ipv6_note: &'static str,
    pub choose_adapter_apply: &'static str,
    pub enter_primary: &'static str,
    pub choose_adapter_reset: &'static str,
    pub load_failed: &'static str,
    pub unexpected_failure: &'static str,
}

pub const ES: Strings = Strings {
    error_prefix: "Error:",
    gui_start_failed: "No se pudo iniciar la interfaz gráfica:",

    kind_physical: "Físico",
    kind_virtual: "Virtual",
    mode_manual: "Manual",
    mode_auto: "Automático (DHCP)",

    cli_about: "Consulta y cambia los DNS de Windows. Sin argumentos abre la interfaz gráfica.",
    cmd_show: "Muestra la configuración DNS actual",
    arg_show_all: "Mostrar también adaptadores virtuales/desconectados",
    cmd_adapters: "Lista todos los adaptadores de red del equipo (activos o no)",
    cmd_profiles: "Lista los perfiles DNS predefinidos",
    cmd_set: "Establece DNS manualmente o con un perfil (cloudflare, google, quad9)",
    arg_set_primary: "DNS primario (IPv4) o nombre de perfil (ver 'profiles')",
    arg_set_secondary: "DNS secundario (IPv4, opcional)",
    arg_adapter: "Nombre del adaptador (por defecto: todos los adaptadores físicos activos)",
    cmd_reset: "Restaura los DNS por defecto (automáticos/DHCP)",

    no_adapters_show: "No hay adaptadores que mostrar (prueba 'show --all' o 'adapters').",
    no_adapters_found: "No se encontraron adaptadores de red.",
    h_name: "Nombre",
    h_status: "Estado",
    h_kind: "Tipo",
    h_mode: "Modo",
    h_dns: "DNS",
    mode_prefix: "Modo:",
    dns_none: "(ninguno)",
    dns_primary: "primario",
    dns_secondary: "secundario",
    dup_adapters: "Hay varios adaptadores llamados '{0}'. Usa el índice: -i {1}",
    no_index_adapter: "No hay ningún adaptador con índice {0}. Usa 'adapters' para ver la lista.",
    adapter_not_found: "Adaptador '{0}' no encontrado. Usa 'adapters' para ver la lista.",
    no_active_adapters: "No hay adaptadores físicos activos. Indica uno con --adapter.",
    set_ok: "DNS actualizados en '{0}'.",
    reset_ok: "DNS restaurados a automático en '{0}'.",
    err_on_adapter: "Error en '{0}': {1}",
    failed_adapters: "{0} adaptador(es) con errores",
    profile_no_secondary: "Un perfil no admite DNS secundario adicional.",
    secondary_equals_primary_cli: "El DNS secundario no puede ser igual al primario.",
    secondary_equals_primary: "El DNS secundario no puede ser igual al primario",

    system_dir_failed: "No se pudo obtener el directorio del sistema",
    unknown_ps_error: "Error desconocido de PowerShell",
    invalid_system_path: "Ruta de sistema inválida",
    ps_spawn_failed: "No se pudo ejecutar PowerShell: {0}",
    ps_no_stdout: "Sin stdout",
    ps_no_stderr: "Sin stderr",
    ps_timeout: "PowerShell tardó demasiado y se canceló",
    ps_wait_failed: "Error esperando a PowerShell: {0}",
    unexpected_response: "Respuesta inesperada: {0}",
    target_gone: "El adaptador '{0}' ya no está disponible; actualiza la lista y reintenta.",
    target_recycled: "El índice {0} ahora corresponde a '{1}', no a '{2}'; no se aplicó ningún cambio.",
    invalid_ipv4: "'{0}' no es una IPv4 válida",
    unusable_dns_ip: "'{0}' no es utilizable como servidor DNS",
    require_admin: "Se requieren permisos de administrador. Ejecuta la aplicación como administrador.",
    relaunch_denied: "Elevación cancelada o denegada",

    subtitle: "Configura los servidores DNS de tus adaptadores de red",
    admin_warn: "Sin permisos de administrador: no se podrán aplicar cambios.",
    btn_relaunch_admin: "Reiniciar como administrador",
    card_adapter: "Adaptador de red",
    card_current: "Configuración actual",
    card_new: "Nueva configuración",
    card_all: "Todos los adaptadores",
    checkbox_show_all: "Mostrar todos",
    btn_refresh: "Actualizar",
    lbl_mode: "Modo",
    lbl_dns_primary: "DNS primario",
    lbl_dns_secondary: "DNS secundario",
    no_adapter_selected: "No hay ningún adaptador seleccionado.",
    lbl_profiles: "Perfiles",
    btn_apply: "Aplicar DNS",
    btn_reset: "Restaurar por defecto (DHCP)",
    requires_admin: "(requiere administrador)",
    ipv6_note: "Restaurar también borra los DNS IPv6 manuales del adaptador.",
    choose_adapter_apply: "Elige un adaptador antes de aplicar DNS.",
    enter_primary: "Introduce un DNS primario.",
    choose_adapter_reset: "Elige un adaptador antes de restaurar.",
    load_failed: "No se pudo cargar la lista de adaptadores: {0}",
    unexpected_failure: "La operación falló inesperadamente. Actualiza la lista y reintenta.",
};

pub const EN: Strings = Strings {
    error_prefix: "Error:",
    gui_start_failed: "Failed to start the graphical interface:",

    kind_physical: "Physical",
    kind_virtual: "Virtual",
    mode_manual: "Manual",
    mode_auto: "Automatic (DHCP)",

    cli_about: "Query and change the DNS settings of Windows. Without arguments it opens the graphical interface.",
    cmd_show: "Show the current DNS configuration",
    arg_show_all: "Also show virtual/disconnected adapters",
    cmd_adapters: "List all network adapters on the machine (active or not)",
    cmd_profiles: "List the predefined DNS profiles",
    cmd_set: "Set DNS manually or with a profile (cloudflare, google, quad9)",
    arg_set_primary: "Primary DNS (IPv4) or profile name (see 'profiles')",
    arg_set_secondary: "Secondary DNS (IPv4, optional)",
    arg_adapter: "Adapter name (default: all active physical adapters)",
    cmd_reset: "Restore the default DNS (automatic/DHCP)",

    no_adapters_show: "No adapters to show (try 'show --all' or 'adapters').",
    no_adapters_found: "No network adapters were found.",
    h_name: "Name",
    h_status: "Status",
    h_kind: "Type",
    h_mode: "Mode",
    h_dns: "DNS",
    mode_prefix: "Mode:",
    dns_none: "(none)",
    dns_primary: "primary",
    dns_secondary: "secondary",
    dup_adapters: "There are several adapters named '{0}'. Use the index: -i {1}",
    no_index_adapter: "There is no adapter with index {0}. Use 'adapters' to see the list.",
    adapter_not_found: "Adapter '{0}' not found. Use 'adapters' to see the list.",
    no_active_adapters: "There are no active physical adapters. Specify one with --adapter.",
    set_ok: "DNS updated on '{0}'.",
    reset_ok: "DNS reset to automatic on '{0}'.",
    err_on_adapter: "Error on '{0}': {1}",
    failed_adapters: "{0} adapter(s) with errors",
    profile_no_secondary: "A profile does not accept an additional secondary DNS.",
    secondary_equals_primary_cli: "The secondary DNS cannot be the same as the primary DNS.",
    secondary_equals_primary: "The secondary DNS cannot be the same as the primary DNS",

    system_dir_failed: "Could not get the system directory",
    unknown_ps_error: "Unknown PowerShell error",
    invalid_system_path: "Invalid system path",
    ps_spawn_failed: "Could not run PowerShell: {0}",
    ps_no_stdout: "No stdout",
    ps_no_stderr: "No stderr",
    ps_timeout: "PowerShell took too long and was cancelled",
    ps_wait_failed: "Error waiting for PowerShell: {0}",
    unexpected_response: "Unexpected response: {0}",
    target_gone: "The adapter '{0}' is no longer available; refresh the list and try again.",
    target_recycled: "Index {0} now belongs to '{1}', not to '{2}'; no changes were applied.",
    invalid_ipv4: "'{0}' is not a valid IPv4 address",
    unusable_dns_ip: "'{0}' is not usable as a DNS server",
    require_admin: "Administrator permissions are required. Run the application as administrator.",
    relaunch_denied: "Elevation cancelled or denied",

    subtitle: "Configure the DNS servers of your network adapters",
    admin_warn: "Without administrator permissions: changes cannot be applied.",
    btn_relaunch_admin: "Restart as administrator",
    card_adapter: "Network adapter",
    card_current: "Current configuration",
    card_new: "New configuration",
    card_all: "All adapters",
    checkbox_show_all: "Show all",
    btn_refresh: "Refresh",
    lbl_mode: "Mode",
    lbl_dns_primary: "Primary DNS",
    lbl_dns_secondary: "Secondary DNS",
    no_adapter_selected: "No adapter is selected.",
    lbl_profiles: "Profiles",
    btn_apply: "Apply DNS",
    btn_reset: "Restore default (DHCP)",
    requires_admin: "(requires administrator)",
    ipv6_note: "Restoring also clears the adapter's manual IPv6 DNS entries.",
    choose_adapter_apply: "Choose an adapter before applying DNS.",
    enter_primary: "Enter a primary DNS.",
    choose_adapter_reset: "Choose an adapter before restoring.",
    load_failed: "Could not load the adapter list: {0}",
    unexpected_failure: "The operation failed unexpectedly. Refresh the list and try again.",
};

impl Lang {
    /// Tabla de cadenas de este idioma.
    pub fn strings(self) -> &'static Strings {
        match self {
            Lang::Es => &ES,
            Lang::En => &EN,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn langid_espanol_detecta_es_y_otros_en() {
        // Español (neutro), España (tradicional), México, España (moderno).
        assert_eq!(from_langid(0x000A), Lang::Es);
        assert_eq!(from_langid(0x040A), Lang::Es);
        assert_eq!(from_langid(0x080A), Lang::Es);
        assert_eq!(from_langid(0x0C0A), Lang::Es);
        // Inglés (EE. UU.), alemán (Alemania), neerlandés y LANGID vacío.
        assert_eq!(from_langid(0x0409), Lang::En);
        assert_eq!(from_langid(0x0407), Lang::En);
        assert_eq!(from_langid(0x0413), Lang::En);
        assert_eq!(from_langid(0x0000), Lang::En);
    }

    #[test]
    fn resolvrlang_acepta_es_y_en_ignora_lo_demas() {
        assert_eq!(parse_override("es"), Some(Lang::Es));
        assert_eq!(parse_override("ES"), Some(Lang::Es));
        assert_eq!(parse_override("  Es  "), Some(Lang::Es));
        assert_eq!(parse_override("en"), Some(Lang::En));
        assert_eq!(parse_override("EN"), Some(Lang::En));
        assert_eq!(parse_override("\ten\t"), Some(Lang::En));
        assert_eq!(parse_override(""), None);
        assert_eq!(parse_override("   "), None);
        assert_eq!(parse_override("fr"), None);
        assert_eq!(parse_override("spanish"), None);
        assert_eq!(parse_override("es;en"), None);
    }

    #[test]
    fn la_ayuda_espanola_no_cambia_byte_a_byte() {
        // Fija el texto español que ve el usuario: si clap o la tabla cambian,
        // este test lo detecta.
        assert_eq!(
            ES.cli_about,
            "Consulta y cambia los DNS de Windows. Sin argumentos abre la interfaz gráfica."
        );
        assert_eq!(ES.cmd_set, "Establece DNS manualmente o con un perfil (cloudflare, google, quad9)");
        assert_eq!(ES.set_ok, "DNS actualizados en '{0}'.");
        assert_eq!(ES.require_admin, "Se requieren permisos de administrador. Ejecuta la aplicación como administrador.");
    }

    #[test]
    fn cada_idioma_tiene_su_tabla() {
        assert_eq!(Lang::Es.strings().cli_about, ES.cli_about);
        assert_eq!(Lang::En.strings().cli_about, EN.cli_about);
        assert_ne!(ES.cli_about, EN.cli_about);
    }
}
