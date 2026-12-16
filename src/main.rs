mod cli;
mod dns;
mod gui;
mod i18n;
mod theme;

use std::os::windows::ffi::OsStrExt;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn FreeConsole() -> i32;
    fn SetDefaultDllDirectories(flags: u32) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, flags: u32) -> i32;
}

const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;

fn wide(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

fn error_box(msg: &str) {
    unsafe { MessageBoxW(0, wide(msg).as_ptr(), wide("Resolvr").as_ptr(), 0x10) };
}

fn main() {
    let t = i18n::lang().strings();
    // Evita el secuestro de DLL: solo se cargan bibliotecas dinámicas desde System32.
    unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };

    // Sin argumentos -> interfaz gráfica (se oculta la consola); con argumentos -> CLI.
    if std::env::args_os().len() <= 1 {
        unsafe { FreeConsole() };
        if let Err(e) = gui::run() {
            error_box(&format!("{}\n{e}", t.gui_start_failed));
            std::process::exit(1);
        }
    } else if let Err(e) = cli::run() {
        eprintln!("{} {e}", t.error_prefix);
        std::process::exit(1);
    }
}
