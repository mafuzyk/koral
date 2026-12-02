use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn main() {
    println!("cargo:rerun-if-changed=assets/koral.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo OUT_DIR"));
    let manifest =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo manifest directory"));
    fs::copy(manifest.join("assets/koral.ico"), out.join("koral.ico"))
        .expect("copy official Windows icon");
    // The ordinal is shared by the executable, native window and tray icon.
    // Keep the RC file and the icon together in OUT_DIR, avoiding absolute
    // paths and any dependency on the current working tree during linking.
    let major = version_part("CARGO_PKG_VERSION_MAJOR");
    let minor = version_part("CARGO_PKG_VERSION_MINOR");
    let patch = version_part("CARGO_PKG_VERSION_PATCH");
    let prerelease = env::var("CARGO_PKG_VERSION_PRE").expect("Cargo prerelease");
    let revision = prerelease
        .rsplit('.')
        .next()
        .and_then(|n| n.parse::<u16>().ok())
        .unwrap_or(0);
    let flags = if prerelease.is_empty() { 0 } else { 2 };
    let display = env::var("CARGO_PKG_VERSION").expect("Cargo package version");
    assert!(
        display
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-+".contains(&b))
    );
    let definition = format!(
        r#"101 ICON "koral.ico"
1 VERSIONINFO
FILEVERSION {major},{minor},{patch},{revision}
PRODUCTVERSION {major},{minor},{patch},{revision}
FILEFLAGSMASK 0x3fL
FILEFLAGS {flags}
FILEOS 0x40004L
FILETYPE 0x1L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "mafuzyk\0"
      VALUE "FileDescription", "Koral\0"
      VALUE "FileVersion", "{display}\0"
      VALUE "InternalName", "koral\0"
      VALUE "ProductName", "Koral\0"
      VALUE "ProductVersion", "{display}\0"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0409, 1200
  END
END
"#
    );
    fs::write(out.join("koral.rc"), definition).expect("write Windows resource definition");

    let target = env::var("TARGET").expect("Cargo target");
    let target_env = env::var("CARGO_CFG_TARGET_ENV").expect("Cargo target environment");
    let resource = match target_env.as_str() {
        "msvc" => {
            let rc = resource_compiler();
            run(Command::new(rc).current_dir(&out).args([
                "/nologo",
                "/fo",
                "koral.res",
                "koral.rc",
            ]));
            out.join("koral.res")
        }
        "gnu" => {
            // Keep MinGW builds usable with their existing target toolchain.
            println!("cargo:rerun-if-env-changed=WINDRES");
            let prefix = match target.split('-').next() {
                Some("x86_64") => "x86_64",
                Some("i686") => "i686",
                Some("aarch64") => "aarch64",
                _ => panic!("unsupported Windows GNU resource target: {target}"),
            };
            let windres = env::var_os("WINDRES")
                .map(PathBuf::from)
                .or_else(|| find_in_path(&format!("{prefix}-w64-mingw32-windres")))
                .or_else(|| find_in_path("windres"))
                .expect(
                    "Windows GNU icon build requires the target toolchain's windres (or WINDRES)",
                );
            run(Command::new(windres).current_dir(&out).args([
                "-i",
                "koral.rc",
                "-O",
                "coff",
                "-o",
                "koral-icon.o",
            ]));
            out.join("koral-icon.o")
        }
        _ => panic!("unsupported Windows resource target environment: {target_env}"),
    };
    assert!(
        resource.is_file(),
        "resource compiler did not produce the icon"
    );
    // Apply to both koral.exe and the feature-gated koral-gui.exe, not
    // libraries, benchmarks or unrelated dependency builds.
    println!("cargo:rustc-link-arg-bins={}", resource.display());
}

fn version_part(name: &str) -> u16 {
    env::var(name)
        .expect("Cargo version component")
        .parse()
        .expect("Windows version components must fit in u16")
}

fn run(command: &mut Command) {
    let output = command
        .output()
        .unwrap_or_else(|error| panic!("could not run {command:?}: {error}"));
    assert!(
        output.status.success(),
        "Windows icon resource compiler failed: {command:?}\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    env::var_os("PATH").and_then(|path| {
        env::split_paths(&path).find_map(|dir| {
            let path = dir.join(name);
            if path.is_file() {
                Some(path)
            } else {
                let exe = path.with_extension("exe");
                exe.is_file().then_some(exe)
            }
        })
    })
}

fn resource_compiler() -> PathBuf {
    for name in [
        "RC",
        "WindowsSdkVerBinPath",
        "WindowsSdkDir",
        "WindowsSDKVersion",
        "ProgramFiles(x86)",
        "ProgramFiles",
    ] {
        println!("cargo:rerun-if-env-changed={name}");
    }

    if let Some(rc) = env::var_os("RC") {
        return PathBuf::from(rc);
    }
    if let Some(rc) = find_in_path("rc.exe") {
        return rc;
    }

    let host = env::var("HOST").expect("Cargo host");
    let host_arch = match host.split('-').next() {
        Some("aarch64") => "arm64",
        Some("i686") => "x86",
        _ => "x64",
    };
    if let Some(bin) = env::var_os("WindowsSdkVerBinPath") {
        let rc = PathBuf::from(bin).join(host_arch).join("rc.exe");
        if rc.is_file() {
            return rc;
        }
    }

    let sdk_root = env::var_os("WindowsSdkDir").map(PathBuf::from);
    let roots = sdk_root.into_iter().chain(
        ["ProgramFiles(x86)", "ProgramFiles"]
            .into_iter()
            .filter_map(env::var_os)
            .map(|root| PathBuf::from(root).join("Windows Kits/10")),
    );
    for root in roots {
        let bin = root.join("bin");
        if let Some(version) = env::var_os("WindowsSDKVersion") {
            let rc = bin.join(version).join(host_arch).join("rc.exe");
            if rc.is_file() {
                return rc;
            }
        }
        if let Some(rc) = newest_sdk_rc(&bin, host_arch) {
            return rc;
        }
        let rc = bin.join(host_arch).join("rc.exe");
        if rc.is_file() {
            return rc;
        }
    }

    panic!("Windows SDK rc.exe was not found; use an existing SDK or set RC to its path");
}

fn newest_sdk_rc(bin: &Path, host_arch: &str) -> Option<PathBuf> {
    fs::read_dir(bin)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let version = entry
                .file_name()
                .to_str()?
                .split('.')
                .map(str::parse::<u32>)
                .collect::<Result<Vec<_>, _>>()
                .ok()?;
            let rc = entry.path().join(host_arch).join("rc.exe");
            rc.is_file().then_some((version, rc))
        })
        .max_by(|left, right| left.0.cmp(&right.0))
        .map(|(_, rc)| rc)
}
