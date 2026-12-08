//! Los navegadores que Windows tiene registrados.

use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW,
    RegGetValueW, RegOpenKeyExW,
};

const CLIENTS: &str = r"SOFTWARE\Clients\StartMenuInternet";

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// La orden de apertura de cada navegador instalado, del equipo y del usuario.
pub fn browser_commands() -> Vec<String> {
    [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER].into_iter().flat_map(commands).collect()
}

fn commands(root: HKEY) -> Vec<String> {
    let mut found = Vec::new();
    let mut key: HKEY = std::ptr::null_mut();
    // SAFETY: las cadenas terminan en cero y los búferes llevan su tamaño real.
    unsafe {
        if RegOpenKeyExW(root, wide(CLIENTS).as_ptr(), 0, KEY_READ, &mut key) != 0 {
            return found;
        }
        for index in 0.. {
            let mut name = [0u16; 256];
            let mut length = name.len() as u32;
            let status = RegEnumKeyExW(
                key,
                index,
                name.as_mut_ptr(),
                &mut length,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            if status != 0 {
                break;
            }
            let sub = format!(r"{}\shell\open\command", String::from_utf16_lossy(&name[..length as usize]));
            let mut value = [0u16; 1024];
            let mut bytes = size_of_val(&value) as u32;
            let status = RegGetValueW(
                key,
                wide(&sub).as_ptr(),
                std::ptr::null(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                value.as_mut_ptr().cast(),
                &mut bytes,
            );
            if status == 0 {
                let units = (bytes as usize / 2).saturating_sub(1);
                found.push(String::from_utf16_lossy(&value[..units]));
            }
        }
        RegCloseKey(key);
    }
    found
}
