//! El icono: cuadrado cobalto con una flecha hacia una bandeja.
//! Lo usan la ventana y `build.rs`, que lo incrusta en el ejecutable.

/// Píxeles RGBA de `size` × `size`, con los bordes suavizados.
pub fn rgba(size: u32) -> Vec<u8> {
    const SAMPLES: u32 = 4;
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (mut inside, mut white) = (0u32, 0u32);
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    // El dibujo está pensado sobre una cuadrícula de 64.
                    let at = |p: u32, s: u32| {
                        (p as f32 + (s as f32 + 0.5) / SAMPLES as f32) * 64.0 / size as f32
                    };
                    let (u, v) = (at(x, sx), at(y, sy));
                    if background(u, v) {
                        inside += 1;
                        white += u32::from(arrow(u, v));
                    }
                }
            }
            let mix = |from: u32, to: u32| ((from * (inside - white) + to * white) / inside.max(1)) as u8;
            let alpha = (inside * 255 / (SAMPLES * SAMPLES)) as u8;
            pixels.extend_from_slice(&[mix(43, 255), mix(68, 255), mix(217, 255), alpha]);
        }
    }
    pixels
}

fn background(x: f32, y: f32) -> bool {
    let corner = |v: f32| (14.0 - v).max(v - 50.0).max(0.0);
    corner(x).powi(2) + corner(y).powi(2) <= 14.0 * 14.0
}

fn arrow(x: f32, y: f32) -> bool {
    let stem = (27.0..37.0).contains(&x) && (12.0..31.0).contains(&y);
    let head = (29.0..45.0).contains(&y) && (x - 32.0).abs() <= 45.0 - y;
    let tray = (15.0..49.0).contains(&x) && (48.0..54.0).contains(&y);
    stem || head || tray
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn esquinas_transparentes_y_flecha_blanca() {
        for size in [16, 32, 256] {
            let pixels = rgba(size);
            assert_eq!(pixels.len(), (size * size * 4) as usize);
            let at = |x: u32, y: u32| &pixels[((y * size + x) * 4) as usize..][..4];
            assert_eq!(at(0, 0)[3], 0, "{size}");
            assert_eq!(at(size / 2, size * 3 / 8), [255, 255, 255, 255], "{size}");
            assert_eq!(at(size / 8, size / 2), [43, 68, 217, 255], "{size}");
        }
    }
}
