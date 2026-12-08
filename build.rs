#[path = "src/logo.rs"]
mod logo;

use image::codecs::ico::{IcoEncoder, IcoFrame};

fn main() {
    println!("cargo:rerun-if-changed=src/logo.rs");
    println!("cargo:rerun-if-changed=build.rs");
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
