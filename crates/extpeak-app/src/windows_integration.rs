//! Integrasi Windows ExtPeak: menu konteks Explorer dan asosiasi file.
//!
//! Semua kunci ditulis per-user di HKCU (tanpa admin). Asosiasi
//! mendaftarkan ExtPeak sebagai pilihan aplikasi (ProgID +
//! OpenWithProgids + SupportedTypes) dan tidak pernah menulis nilai
//! default ekstensi, sehingga tidak memaksa ExtPeak menjadi default.
//! Menu konteks klasik memakai verb statis registry; di Windows 11
//! verb ini muncul di "Show more options".

use std::io;
use std::path::Path;

use crate::settings::LanguageSetting;

pub const PROGID: &str = "ExtPeak.Archive";
pub const EXTENSIONS: [&str; 24] = [
    "zip", "7z", "rar", "tar", "gz", "xz", "bz2", "zst", "tgz", "txz", "tbz2", "001", "z01", "r00", "cab", "arj", "lzh", "lha", "z", "iso", "jar", "uue", "lz", "zipx",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryOp {
    pub key: String,
    /// None = nilai default kunci.
    pub name: Option<String>,
    pub value: String,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RegistryPlan {
    pub set: Vec<RegistryOp>,
    pub delete_keys: Vec<String>,
    pub delete_values: Vec<(String, String)>,
}

fn set(
    plan: &mut RegistryPlan,
    key: impl Into<String>,
    name: Option<&str>,
    value: impl Into<String>,
) {
    plan.set.push(RegistryOp {
        key: key.into(),
        name: name.map(str::to_string),
        value: value.into(),
    });
}

fn quoted_exe(exe: &Path) -> String {
    format!("\"{}\"", exe.to_string_lossy())
}

pub fn build_plan(
    exe: &Path,
    context_menu: bool,
    file_associations: bool,
    language: LanguageSetting,
) -> RegistryPlan {
    let mut plan = RegistryPlan::default();
    let exe_q = quoted_exe(exe);
    let exe_name = exe
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "extpeak.exe".into());
    let (open_label, here_label, folder_label, create_label, type_name) = match language {
        LanguageSetting::Indonesian => (
            "Buka dengan ExtPeak",
            "Ekstrak di sini",
            "Ekstrak ke folder arsip",
            "Buat arsip dengan ExtPeak",
            "Arsip ExtPeak",
        ),
        LanguageSetting::English => (
            "Open with ExtPeak",
            "Extract here",
            "Extract to archive folder",
            "Create archive with ExtPeak",
            "ExtPeak Archive",
        ),
    };

    if file_associations {
        let progid = format!("Software\\Classes\\{PROGID}");
        set(&mut plan, &progid, None, type_name);
        set(&mut plan, &progid, Some("FriendlyTypeName"), type_name);
        set(
            &mut plan,
            format!("{progid}\\DefaultIcon"),
            None,
            format!("{},0", exe.to_string_lossy()),
        );
        set(
            &mut plan,
            format!("{progid}\\shell\\open\\command"),
            None,
            format!("{exe_q} \"%1\""),
        );
        let app = format!("Software\\Classes\\Applications\\{exe_name}");
        set(&mut plan, app.clone(), Some("FriendlyAppName"), "ExtPeak");
        set(
            &mut plan,
            format!("{app}\\shell\\open\\command"),
            None,
            format!("{exe_q} \"%1\""),
        );
        for ext in EXTENSIONS {
            set(
                &mut plan,
                format!("{app}\\SupportedTypes"),
                Some(&format!(".{ext}")),
                "",
            );
            set(
                &mut plan,
                format!("Software\\Classes\\.{ext}\\OpenWithProgids"),
                Some(PROGID),
                "",
            );
            set(
                &mut plan,
                "Software\\ExtPeak\\Capabilities\\FileAssociations",
                Some(&format!(".{ext}")),
                PROGID,
            );
        }
        set(
            &mut plan,
            "Software\\RegisteredApplications",
            Some("ExtPeak"),
            "Software\\ExtPeak\\Capabilities",
        );
        set(
            &mut plan,
            "Software\\ExtPeak\\Capabilities",
            Some("ApplicationName"),
            "ExtPeak",
        );
        set(
            &mut plan,
            "Software\\ExtPeak\\Capabilities",
            Some("ApplicationDescription"),
            type_name,
        );
    } else {
        plan.delete_keys
            .push(format!("Software\\Classes\\{PROGID}"));
        plan.delete_keys
            .push(format!("Software\\Classes\\Applications\\{exe_name}"));
        plan.delete_keys.push("Software\\ExtPeak".into());
        plan.delete_values
            .push(("Software\\RegisteredApplications".into(), "ExtPeak".into()));
        for ext in EXTENSIONS {
            plan.delete_values.push((
                format!("Software\\Classes\\.{ext}\\OpenWithProgids"),
                PROGID.into(),
            ));
        }
    }

    if context_menu {
        for ext in EXTENSIONS {
            let base = format!("Software\\Classes\\SystemFileAssociations\\.{ext}\\shell");
            for (verb, label, args) in [
                ("ExtPeak.Open", open_label, "\"%1\""),
                ("ExtPeak.ExtractHere", here_label, "--extract-here \"%1\""),
                (
                    "ExtPeak.ExtractFolder",
                    folder_label,
                    "--extract-folder \"%1\"",
                ),
            ] {
                set(&mut plan, format!("{base}\\{verb}"), None, label);
                set(
                    &mut plan,
                    format!("{base}\\{verb}"),
                    Some("Icon"),
                    quoted_exe(exe),
                );
                set(
                    &mut plan,
                    format!("{base}\\{verb}\\command"),
                    None,
                    format!("{exe_q} {args}"),
                );
            }
        }
        let dir_verb = "Software\\Classes\\Directory\\shell\\ExtPeak.CreateArchive";
        set(&mut plan, dir_verb, None, create_label);
        set(&mut plan, dir_verb, Some("Icon"), quoted_exe(exe));
        set(
            &mut plan,
            format!("{dir_verb}\\command"),
            None,
            format!("{exe_q} --create \"%1\""),
        );
    } else {
        for ext in EXTENSIONS {
            for verb in [
                "ExtPeak.Open",
                "ExtPeak.ExtractHere",
                "ExtPeak.ExtractFolder",
            ] {
                plan.delete_keys.push(format!(
                    "Software\\Classes\\SystemFileAssociations\\.{ext}\\shell\\{verb}"
                ));
            }
        }
        plan.delete_keys
            .push("Software\\Classes\\Directory\\shell\\ExtPeak.CreateArchive".into());
    }
    plan
}

#[cfg(windows)]
fn apply_plan(plan: &RegistryPlan) -> io::Result<()> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    for key in &plan.delete_keys {
        match hkcu.delete_subkey_all(key) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    for (key, name) in &plan.delete_values {
        match hkcu.open_subkey_with_flags(key, KEY_SET_VALUE) {
            Ok(open) => match open.delete_value(name) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    for op in &plan.set {
        let (key, _) = hkcu.create_subkey(&op.key)?;
        key.set_value(op.name.as_deref().unwrap_or(""), &op.value)?;
    }
    Ok(())
}

#[cfg(not(windows))]
fn apply_plan(_plan: &RegistryPlan) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "integrasi Explorer hanya tersedia di Windows",
    ))
}

pub fn apply_integration(
    context_menu: bool,
    file_associations: bool,
    language: LanguageSetting,
) -> io::Result<()> {
    let exe = std::env::current_exe()?;
    if exe.to_str().is_none() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "path ExtPeak non-Unicode tidak didukung untuk integrasi Explorer",
        ));
    }
    let plan = build_plan(&exe, context_menu, file_associations, language);
    apply_plan(&plan)?;
    #[cfg(windows)]
    {
        use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
        // SAFETY: SHChangeNotify dengan SHCNE_ASSOCCHANGED tidak
        // membaca pointer item; kedua item null sesuai dokumentasi.
        unsafe {
            SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::LanguageSetting;
    use std::path::PathBuf;

    #[test]
    fn association_plan_never_sets_extension_default() {
        let plan = build_plan(
            &PathBuf::from("C:\\Program Files\\ExtPeak\\extpeak.exe"),
            true,
            true,
            LanguageSetting::Indonesian,
        );
        assert!(plan.set.iter().any(|op| {
            op.key == "Software\\Classes\\ExtPeak.Archive\\shell\\open\\command"
                && op.value.contains("extpeak.exe")
        }));
        assert!(plan.set.iter().any(|op| {
            op.key == "Software\\Classes\\.zip\\OpenWithProgids"
                && op.name.as_deref() == Some("ExtPeak.Archive")
        }));
        assert!(!plan
            .set
            .iter()
            .any(|op| { op.key == "Software\\Classes\\.zip" && op.name.is_none() }));
        assert!(plan.set.iter().any(|op| {
            op.key
                .contains("SystemFileAssociations\\.zip\\shell\\ExtPeak.ExtractHere\\command")
                && op.value.contains("--extract-here")
        }));
    }

    #[test]
    fn disabled_features_plan_removals() {
        let plan = build_plan(
            &PathBuf::from("C:\\ExtPeak\\extpeak.exe"),
            false,
            false,
            LanguageSetting::English,
        );
        assert!(plan.set.is_empty());
        assert!(plan
            .delete_keys
            .iter()
            .any(|k| k == "Software\\Classes\\ExtPeak.Archive"));
        assert!(plan.delete_values.iter().any(|(k, n)| k
            == "Software\\Classes\\.zip\\OpenWithProgids"
            && n == "ExtPeak.Archive"));
    }
}
