#[path = "src/logo.rs"]
#[cfg_attr(not(windows), allow(dead_code))]
mod logo;

fn main() {
    println!("cargo:rerun-if-changed=src/logo.rs");
    println!("cargo:rerun-if-changed=build.rs");
    // El icono del .exe solo hace falta al compilar para Windows.
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        embed_icon();
    }
}

#[cfg(windows)]
fn embed_icon() {
    use image::codecs::ico::{IcoEncoder, IcoFrame};
    let frames: Vec<IcoFrame> = [16, 20, 24, 32, 48, 64, 256]
        .into_iter()
        .map(|size| {
            IcoFrame::as_png(&logo::rgba(size), size, size, image::ExtendedColorType::Rgba8)
                .expect("icono")
        })
        .collect();
    let path = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR")).join("multidown.ico");
    let file = std::fs::File::create(&path).expect("crear el icono");
    IcoEncoder::new(file).encode_images(&frames).expect("escribir el icono");
    winresource::WindowsResource::new()
        .set_icon(path.to_str().expect("ruta"))
        .compile()
        .expect("incrustar el icono");
}
