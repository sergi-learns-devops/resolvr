//! Lógica de red: consulta y modificación de DNS mediante PowerShell.
//!
//! Medidas de seguridad:
//! - PowerShell se invoca por ruta absoluta (System32), nunca por PATH.
//! - El entorno del proceso hijo se reconstruye desde cero (sin PSModulePath
//!   del usuario) y no se usa `-ExecutionPolicy Bypass`.
//! - Los valores del usuario viajan por variables de entorno, nunca dentro
//!   del texto del script.
//! - Los adaptadores se identifican por índice (no por nombre/comodín).

use serde::{Deserialize, Deserializer};
use std::ffi::{OsStr, OsString, c_void};
use std::io::Read;
use std::net::Ipv4Addr;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::i18n::{self, Strings};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const PS_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_ERR_LEN: usize = 300;

/// `TOKEN_QUERY`: permiso mínimo para leer información del token.
const TOKEN_QUERY: u32 = 0x0008;
/// `TokenElevation` dentro del enum `TOKEN_INFORMATION_CLASS`.
const TOKEN_ELEVATION_CLASS: i32 = 20;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetSystemDirectoryW(buf: *mut u16, size: u32) -> u32;
    fn GetCurrentProcess() -> isize;
    fn CloseHandle(handle: isize) -> i32;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn OpenProcessToken(process: isize, access: u32, token: *mut isize) -> i32;
    fn GetTokenInformation(token: isize, class: i32, info: *mut c_void, len: u32, ret_len: *mut u32) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn ShellExecuteW(hwnd: isize, op: *const u16, file: *const u16, params: *const u16, dir: *const u16, show: i32) -> isize;
}

/// Contenido de `TokenElevation`: un único `DWORD`.
#[repr(C)]
struct TokenElevationInfo {
    token_is_elevated: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Adapter {
    pub name: String,
    pub if_index: u32,
    pub status: String,
    pub description: String,
    /// Adaptador físico (no VMware, Bluetooth PAN virtual, etc.)
    pub hardware: bool,
    /// Servidores DNS IPv4 en uso actualmente.
    #[serde(default, deserialize_with = "null_as_empty")]
    pub dns: Vec<String>,
    /// true = DNS fijados manualmente; false = automáticos (DHCP).
    pub manual: bool,
}

/// Acepta `null`, ausencia o lista con elementos `null` como lista vacía/filtrada.
fn null_as_empty<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let v: Option<Vec<Option<String>>> = Option::deserialize(d)?;
    Ok(v.unwrap_or_default().into_iter().flatten().collect())
}

impl Adapter {
    pub fn is_up(&self) -> bool {
        self.status.eq_ignore_ascii_case("Up")
    }
    pub fn kind_label(&self, t: &Strings) -> &'static str {
        if self.hardware { t.kind_physical } else { t.kind_virtual }
    }
    pub fn mode_label(&self, t: &Strings) -> &'static str {
        if self.manual { t.mode_manual } else { t.mode_auto }
    }
}

/// Perfil DNS predefinido.
pub struct Profile {
    pub name: &'static str,
    pub label: &'static str,
    pub primary: &'static str,
    pub secondary: &'static str,
}

pub const PROFILES: &[Profile] = &[
    Profile { name: "cloudflare", label: "Cloudflare", primary: "1.1.1.1", secondary: "1.0.0.1" },
    Profile { name: "google", label: "Google", primary: "8.8.8.8", secondary: "8.8.4.4" },
    Profile { name: "quad9", label: "Quad9", primary: "9.9.9.9", secondary: "149.112.112.112" },
];

pub fn find_profile(name: &str) -> Option<&'static Profile> {
    PROFILES.iter().find(|p| p.name.eq_ignore_ascii_case(name.trim()))
}

/// `C:\Windows\Fonts`, derivado del directorio de sistema (no de variables de entorno).
pub fn fonts_dir() -> Option<PathBuf> {
    system_dir().ok()?.parent().map(|w| w.join("Fonts"))
}

fn system_dir_with(t: &Strings) -> Result<PathBuf, String> {
    let mut buf = [0u16; 260];
    let n = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() {
        return Err(t.system_dir_failed.into());
    }
    Ok(PathBuf::from(OsString::from_wide(&buf[..n])))
}

fn system_dir() -> Result<PathBuf, String> {
    system_dir_with(i18n::lang().strings())
}

/// Mensaje de error acotado y en una sola línea.
fn sanitize_with(msg: &str, t: &Strings) -> String {
    let one_line = msg.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.is_empty() {
        return t.unknown_ps_error.into();
    }
    let mut s: String = one_line.chars().take(MAX_ERR_LEN).collect();
    if one_line.chars().count() > MAX_ERR_LEN {
        s.push('…');
    }
    s
}

/// Solo para pruebas: los puntos de entrada reales pasan la tabla explícita.
#[cfg(test)]
fn sanitize(msg: &str) -> String {
    sanitize_with(msg, i18n::lang().strings())
}

fn powershell_with(script: &str, envs: &[(&str, &str)], t: &Strings) -> Result<String, String> {
    let sys = system_dir_with(t)?;
    let win = sys.parent().ok_or_else(|| t.invalid_system_path.to_string())?.to_path_buf();
    let ps_dir = sys.join("WindowsPowerShell").join("v1.0");
    let full = format!(
        "$ErrorActionPreference='Stop'; try {{ [Console]::OutputEncoding=[Text.Encoding]::UTF8; \
         Import-Module NetAdapter,DnsClient; {script} }} \
         catch {{ [Console]::Error.WriteLine($_.Exception.Message); exit 1 }}"
    );

    let mut cmd = Command::new(ps_dir.join("powershell.exe"));
    cmd.env_clear()
        .env("SystemRoot", &win)
        .env("windir", &win)
        .env("PATH", &sys)
        .env("PSModulePath", ps_dir.join("Modules"));
    for k in ["TEMP", "TMP", "USERPROFILE", "LOCALAPPDATA", "APPDATA"] {
        if let Some(v) = std::env::var_os(k) {
            cmd.env(k, v);
        }
    }
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", &full])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW);
    for (k, v) in envs {
        cmd.env(k, v);
    }

    let mut child = cmd.spawn().map_err(|e| i18n::fmt(t.ps_spawn_failed, &[&e.to_string()]))?;
    let mut so = child.stdout.take().ok_or_else(|| t.ps_no_stdout.to_string())?;
    let mut se = child.stderr.take().ok_or_else(|| t.ps_no_stderr.to_string())?;
    let h_out = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = so.read_to_end(&mut b);
        b
    });
    let h_err = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = se.read_to_end(&mut b);
        b
    });

    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if start.elapsed() > PS_TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(t.ps_timeout.into());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(40)),
            Err(e) => return Err(i18n::fmt(t.ps_wait_failed, &[&e.to_string()])),
        }
    };
    let out = h_out.join().unwrap_or_default();
    let err = h_err.join().unwrap_or_default();
    if status.success() {
        Ok(String::from_utf8_lossy(&out).into_owned())
    } else {
        Err(sanitize_with(&String::from_utf8_lossy(&err), t))
    }
}

fn powershell(script: &str, envs: &[(&str, &str)]) -> Result<String, String> {
    powershell_with(script, envs, i18n::lang().strings())
}

pub fn parse_adapters_with(json: &str, t: &Strings) -> Result<Vec<Adapter>, String> {
    let t_json = json.trim().trim_start_matches('\u{feff}');
    if t_json.is_empty() {
        return Ok(vec![]);
    }
    serde_json::from_str(t_json).map_err(|e| i18n::fmt(t.unexpected_response, &[&e.to_string()]))
}

pub fn parse_adapters(json: &str) -> Result<Vec<Adapter>, String> {
    parse_adapters_with(json, i18n::lang().strings())
}

pub fn list_adapters() -> Result<Vec<Adapter>, String> {
    let script = r#"
$r = @(Get-NetAdapter | ForEach-Object {
  $g = $_.InterfaceGuid
  $ns = (Get-ItemProperty "HKLM:\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\$g" -ErrorAction SilentlyContinue).NameServer
  $dns = @((Get-DnsClientServerAddress -InterfaceIndex $_.ifIndex -AddressFamily IPv4 -ErrorAction SilentlyContinue).ServerAddresses | Where-Object { $_ })
  [pscustomobject]@{
    Name = [string]$_.Name; IfIndex = [uint32]$_.ifIndex; Status = [string]$_.Status
    Description = [string]$_.InterfaceDescription
    Hardware = [bool]$_.HardwareInterface
    Dns = $dns; Manual = [bool]$ns
  }
})
ConvertTo-Json -InputObject $r -Compress -Depth 3
"#;
    parse_adapters(&powershell(script, &[])?)
}

/// `true` solo si el proceso corre con un token **elevado**.
///
/// Se consulta `TokenElevation` en vez de `IsUserAnAdmin`, que mide la
/// pertenencia al grupo Administradores: en un token filtrado por UAC (miembro
/// del grupo sin elevar) devuelve `true`, con lo que la aplicación intentaría
/// escribir el registro sin permiso y el usuario vería el error crudo de
/// PowerShell en lugar del aviso de permisos.
pub fn is_admin() -> bool {
    unsafe {
        let mut token: isize = 0;
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut info = TokenElevationInfo { token_is_elevated: 0 };
        let mut ret_len: u32 = 0;
        let ok = GetTokenInformation(
            token,
            TOKEN_ELEVATION_CLASS,
            std::ptr::addr_of_mut!(info).cast::<c_void>(),
            std::mem::size_of::<TokenElevationInfo>() as u32,
            &mut ret_len,
        );
        CloseHandle(token);
        ok != 0 && info.token_is_elevated != 0
    }
}

/// Revalida que `if_index` siga siendo el adaptador que el usuario eligió.
///
/// Windows recicla los índices de interfaz: entre que la GUI lee la lista y que
/// PowerShell aplica el cambio pueden pasar segundos, y el mismo índice puede
/// pasar a pertenecer a otro adaptador (USB desconectado, VPN caída, etc.).
/// Escribir sin revalidar deja el DNS nuevo en el adaptador equivocado.
pub fn verify_target_with<'a>(list: &'a [Adapter], if_index: u32, expected_name: &str, t: &Strings) -> Result<&'a Adapter, String> {
    match list.iter().find(|a| a.if_index == if_index) {
        None => Err(i18n::fmt(t.target_gone, &[expected_name])),
        Some(a) if a.name == expected_name => Ok(a),
        Some(a) => Err(i18n::fmt(
            t.target_recycled,
            &[&if_index.to_string(), &a.name, expected_name],
        )),
    }
}

pub fn verify_target<'a>(list: &'a [Adapter], if_index: u32, expected_name: &str) -> Result<&'a Adapter, String> {
    verify_target_with(list, if_index, expected_name, i18n::lang().strings())
}

/// Valida una IPv4 usable como servidor DNS.
pub fn parse_ip_with(s: &str, t: &Strings) -> Result<Ipv4Addr, String> {
    let ip: Ipv4Addr = s.trim().parse().map_err(|_| i18n::fmt(t.invalid_ipv4, &[s.trim()]))?;
    let o = ip.octets();
    // 0.0.0.0, broadcast, multicast, 240/4 reservado y link-local APIPA.
    // El loopback se permite a propósito: un resolver local escucha en 127.0.0.1.
    if ip.is_unspecified() || ip.is_broadcast() || ip.is_multicast() || o[0] >= 240 || (o[0] == 169 && o[1] == 254) {
        return Err(i18n::fmt(t.unusable_dns_ip, &[&ip.to_string()]));
    }
    Ok(ip)
}

/// Solo para pruebas: los puntos de entrada reales pasan la tabla explícita.
#[cfg(test)]
pub fn parse_ip(s: &str) -> Result<Ipv4Addr, String> {
    parse_ip_with(s, i18n::lang().strings())
}

pub fn require_admin_with(t: &Strings) -> Result<(), String> {
    if is_admin() {
        Ok(())
    } else {
        Err(t.require_admin.into())
    }
}

pub fn set_dns_with(if_index: u32, primary: Ipv4Addr, secondary: Option<Ipv4Addr>, t: &Strings) -> Result<(), String> {
    require_admin_with(t)?;
    let mut servers = primary.to_string();
    if let Some(s) = secondary {
        if s == primary {
            return Err(t.secondary_equals_primary.into());
        }
        servers.push(',');
        servers.push_str(&s.to_string());
    }
    powershell_with(
        "Set-DnsClientServerAddress -InterfaceIndex ([uint32]$env:RESOLVR_IFINDEX) -ServerAddresses ($env:RESOLVR_SERVERS -split ','); \
         Clear-DnsClientCache -ErrorAction SilentlyContinue",
        &[("RESOLVR_IFINDEX", &if_index.to_string()), ("RESOLVR_SERVERS", &servers)],
        t,
    )
    .map(|_| ())
}

pub fn reset_dns_with(if_index: u32, t: &Strings) -> Result<(), String> {
    require_admin_with(t)?;
    powershell_with(
        "Set-DnsClientServerAddress -InterfaceIndex ([uint32]$env:RESOLVR_IFINDEX) -ResetServerAddresses; \
         Clear-DnsClientCache -ErrorAction SilentlyContinue",
        &[("RESOLVR_IFINDEX", &if_index.to_string())],
        t,
    )
    .map(|_| ())
}

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

/// Relanza este ejecutable con elevación (UAC) sin pasar por PowerShell.
pub fn relaunch_as_admin_with(t: &Strings) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let verb = wide(OsStr::new("runas"));
    let file = wide(exe.as_os_str());
    let r = unsafe { ShellExecuteW(0, verb.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), 1) };
    if r > 32 {
        Ok(())
    } else {
        Err(t.relaunch_denied.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ip_validas_e_invalidas() {
        assert!(parse_ip("1.1.1.1").is_ok());
        assert!(parse_ip(" 8.8.8.8 ").is_ok());
        assert!(parse_ip("127.0.0.1").is_ok());
        for bad in ["", "1.1.1", "01.1.1.1", "999.1.1.1", "0.0.0.0", "255.255.255.255", "224.0.0.1", "250.1.1.1", "a.b.c.d"] {
            assert!(parse_ip(bad).is_err(), "{bad} debería fallar");
        }
    }

    #[test]
    fn perfiles_validos() {
        for p in PROFILES {
            assert!(parse_ip(p.primary).is_ok() && parse_ip(p.secondary).is_ok());
        }
        assert!(find_profile(" Google ").is_some());
        assert!(find_profile("nope").is_none());
    }

    #[test]
    fn parse_adapters_casos() {
        assert!(parse_adapters("").unwrap().is_empty());
        assert!(parse_adapters("[]").unwrap().is_empty());
        let j = r#"[{"Name":"Ñ [1]*","IfIndex":3,"Status":"Up","Description":"d","Hardware":true,"Dns":[null,"1.1.1.1"],"Manual":true},
                    {"Name":"b","IfIndex":4,"Status":"Down","Description":"d","Hardware":false,"Dns":null,"Manual":false}]"#;
        let v = parse_adapters(j).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].dns, vec!["1.1.1.1"]);
        assert!(v[1].dns.is_empty());
        assert!(parse_adapters("\u{feff}[]").unwrap().is_empty());
    }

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
    fn rechaza_link_local_y_permite_loopback() {
        // Link-local (169.254.0.0/16) nunca es un servidor DNS útil.
        assert!(parse_ip("169.254.1.1").is_err());
        assert!(parse_ip("169.254.0.1").is_err());
        // Fuera del rango link-local sigue siendo válido.
        assert!(parse_ip("169.253.0.1").is_ok());
        // Loopback se permite a propósito: un resolver local (Pi-hole,
        // unbound) escucha en 127.0.0.1.
        assert!(parse_ip("127.0.0.1").is_ok());
    }

    #[test]
    fn verify_target_revalida_identidad() {
        use crate::i18n;
        let list = vec![adapter("Wi-Fi", 7), adapter("Ethernet", 9)];
        assert_eq!(verify_target_with(&list, 7, "Wi-Fi", &i18n::ES).unwrap().name, "Wi-Fi");

        // El adaptador desapareció entre la lectura y la escritura.
        let e = verify_target_with(&list, 11, "Wi-Fi", &i18n::ES).unwrap_err();
        assert!(e.contains("ya no está disponible"), "{e}");

        // El índice fue reciclado por otro adaptador.
        let e = verify_target_with(&list, 7, "Ethernet", &i18n::ES).unwrap_err();
        assert!(e.contains("Ethernet") && e.contains("no se aplicó ningún cambio"), "{e}");

        assert!(verify_target_with(&[], 7, "Wi-Fi", &i18n::ES).is_err());
    }

    #[test]
    fn mensajes_dns_en_ambos_idiomas() {
        use crate::i18n;
        // Español (comportamiento de hoy) y english en el mismo recorrido.
        assert!(parse_ip_with("1.1.1", &i18n::ES).unwrap_err().contains("no es una IPv4 válida"));
        assert!(parse_ip_with("1.1.1", &i18n::EN).unwrap_err().contains("is not a valid IPv4 address"));
        assert!(parse_ip_with("0.0.0.0", &i18n::EN).unwrap_err().contains("not usable as a DNS server"));
        let e = verify_target_with(&[], 7, "Wi-Fi", &i18n::EN).unwrap_err();
        assert!(e.contains("no longer available"), "{e}");
        assert_eq!(sanitize_with("", &i18n::ES), "Error desconocido de PowerShell");
        assert_eq!(sanitize_with("", &i18n::EN), "Unknown PowerShell error");
    }

    #[test]
    fn require_admin_avisa_en_ambos_idiomas() {
        use crate::i18n;
        let es = require_admin_with(&i18n::ES);
        let en = require_admin_with(&i18n::EN);
        if is_admin() {
            assert!(es.is_ok() && en.is_ok());
        } else {
            assert!(es.unwrap_err().contains("administrador"));
            assert!(en.unwrap_err().contains("administrator"));
        }
    }

    #[test]
    fn is_admin_consulta_el_token_sin_paniquear() {
        assert_eq!(is_admin(), is_admin());
    }

    #[test]
    fn sanitize_acota() {
        assert_eq!(sanitize("a\r\n  b"), "a b");
        assert!(sanitize(&"x".repeat(1000)).chars().count() <= MAX_ERR_LEN + 1);
    }
}
