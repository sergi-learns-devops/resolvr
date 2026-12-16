fn main() {
    println!("cargo:rerun-if-changed=assets/resolvr.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/resolvr.ico");
        res.compile().expect("no se pudo incrustar el icono del ejecutable");
    }
}
