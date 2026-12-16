//! Lists Picasso under Open with for photos and videos on Windows, for the
//! signed-in user only, so no administrator rights are needed. macOS reads
//! the same from the app bundle's `Info.plist`, and Linux from
//! `picasso.desktop`.

/// The name Windows files Picasso's own entries under.
#[cfg_attr(not(windows), allow(dead_code))]
const APP_KEY: &str = r"Software\Classes\Applications\picasso.exe";

/// Every registry value to write, as (key under `HKEY_CURRENT_USER`, value
/// name, text); an empty name is the key's default value.
#[cfg_attr(not(windows), allow(dead_code))]
fn entries(exe: &str) -> Vec<(String, String, String)> {
    let mut entries = vec![
        (
            APP_KEY.to_string(),
            "FriendlyAppName".into(),
            "Picasso".into(),
        ),
        (
            format!(r"{APP_KEY}\shell\open\command"),
            String::new(),
            format!("\"{exe}\" \"%1\""),
        ),
        (
            format!(r"{APP_KEY}\DefaultIcon"),
            String::new(),
            format!("\"{exe}\",0"),
        ),
    ];
    for ext in crate::types::FileType::ALL
        .into_iter()
        .flat_map(|kind| kind.extensions().iter())
    {
        entries.push((
            format!(r"{APP_KEY}\SupportedTypes"),
            format!(".{ext}"),
            String::new(),
        ));
        entries.push((
            format!(r"Software\Classes\.{ext}\OpenWithList\picasso.exe"),
            String::new(),
            String::new(),
        ));
    }
    entries
}

/// Adds Picasso, where it is now, to Open with for every photo and video
/// type it shows.
#[cfg(windows)]
pub fn register() -> Result<(), String> {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
        REG_OPTION_NON_VOLATILE, REG_SZ,
    };
    use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};

    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain(Some(0)).collect() };
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    let exe = exe.to_string_lossy();
    for (key, name, value) in entries(&exe) {
        let mut handle: HKEY = std::ptr::null_mut();
        let key = wide(&key);
        // SAFETY: the strings are NUL-terminated UTF-16 that outlive the
        // calls, and the handle is closed once its value is written.
        unsafe {
            let status = RegCreateKeyExW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                std::ptr::null(),
                &mut handle,
                std::ptr::null_mut(),
            );
            if status != 0 {
                return Err(std::io::Error::from_raw_os_error(status as i32).to_string());
            }
            let name = wide(&name);
            let value = wide(&value);
            let status = RegSetValueExW(
                handle,
                name.as_ptr(),
                0,
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * 2) as u32,
            );
            RegCloseKey(handle);
            if status != 0 {
                return Err(std::io::Error::from_raw_os_error(status as i32).to_string());
            }
        }
    }
    // SAFETY: tells the shell file associations changed; takes no items.
    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED as i32,
            SHCNF_IDLIST,
            std::ptr::null(),
            std::ptr::null(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_with_names_the_program_and_every_type_it_shows() {
        let entries = entries(r"C:\Apps\picasso.exe");
        let value = |key: &str, name: &str| {
            entries
                .iter()
                .find(|(k, n, _)| k == key && n == name)
                .map(|(_, _, value)| value.as_str())
        };
        assert_eq!(
            value(&format!(r"{APP_KEY}\shell\open\command"), ""),
            Some(r#""C:\Apps\picasso.exe" "%1""#)
        );
        assert_eq!(
            value(&format!(r"{APP_KEY}\SupportedTypes"), ".jpg"),
            Some("")
        );
        assert_eq!(
            value(&format!(r"{APP_KEY}\SupportedTypes"), ".nef"),
            Some("")
        );
        assert_eq!(
            value(&format!(r"{APP_KEY}\SupportedTypes"), ".mp4"),
            Some("")
        );
        assert_eq!(
            value(r"Software\Classes\.heic\OpenWithList\picasso.exe", ""),
            Some("")
        );
    }
}
