//! Build the Microsoft Store MSIX. The Store re-signs the package, so this
//! writes an unsigned archive. The identity file is a placeholder until Partner
//! Center assigns the real package name and publisher.

use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

const LOGOS: [&str; 4] = [
    "StoreLogo.png",
    "Square44x44Logo.png",
    "Square150x150Logo.png",
    "Wide310x150Logo.png",
];

pub fn package(root: &Path) -> Result<PathBuf> {
    ensure!(
        cfg!(windows),
        "The Microsoft Store package is built on Windows"
    );
    let identity = identity(root)?;
    let version = package_version(root)?;
    build(root)?;
    let binary = root.join("target/release/markraft-app.exe");
    ensure!(binary.is_file(), "missing {}", binary.display());

    let stage = root.join("target/microsoft-store/stage");
    if stage.exists() {
        fs::remove_dir_all(&stage)?;
    }
    fs::create_dir_all(stage.join("Assets"))?;
    fs::copy(&binary, stage.join("markraft-app.exe"))?;
    copy_runtime(root, &stage)?;
    for logo in LOGOS {
        let source = root.join("packaging/windows/Assets").join(logo);
        ensure!(source.is_file(), "missing {}", source.display());
        fs::copy(&source, stage.join("Assets").join(logo))?;
    }
    fs::write(
        stage.join("AppxManifest.xml"),
        manifest(&identity, &version),
    )?;

    let output = root.join(format!(
        "target/microsoft-store/Markraft-{version}-x64.msix"
    ));
    if output.exists() {
        fs::remove_file(&output)?;
    }
    let makeappx = makeappx()?;
    let status = Command::new(&makeappx)
        .args(["pack", "/d"])
        .arg(&stage)
        .arg("/p")
        .arg(&output)
        .arg("/o")
        .status()
        .with_context(|| format!("Run {}", makeappx.display()))?;
    ensure!(status.success(), "makeappx failed with {status}");
    if identity.placeholder {
        eprintln!(
            "Packed {} with the placeholder identity {} / {}. Replace packaging/windows/identity.json with the values from Partner Center before submitting.",
            output.display(),
            identity.name,
            identity.publisher
        );
    }
    Ok(output)
}

struct Identity {
    name: String,
    publisher: String,
    publisher_display_name: String,
    placeholder: bool,
}

fn identity(root: &Path) -> Result<Identity> {
    let path = root.join("packaging/windows/identity.json");
    let text = fs::read_to_string(&path).with_context(|| format!("Read {}", path.display()))?;
    let value: Value = serde_json::from_str(&text)?;
    let field = |key: &str| -> Result<String> {
        value
            .get(key)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
            .with_context(|| format!("{key} is missing from {}", path.display()))
    };
    Ok(Identity {
        name: field("name")?,
        publisher: field("publisher")?,
        publisher_display_name: field("publisherDisplayName")?,
        placeholder: value
            .get("placeholder")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

fn package_version(root: &Path) -> Result<String> {
    let text = fs::read_to_string(root.join("Cargo.toml"))?;
    let version = text
        .lines()
        .skip_while(|line| line.trim() != "[workspace.package]")
        .skip(1)
        .find_map(|line| {
            line.trim()
                .strip_prefix("version = ")
                .map(|value| value.trim_matches('"').to_owned())
        })
        .context("Cargo.toml has no workspace package version")?;
    let parts: Vec<_> = version.split('.').collect();
    ensure!(
        parts.len() == 3
            && parts
                .iter()
                .all(|part| part.bytes().all(|b| b.is_ascii_digit())),
        "Expected a major.minor.patch version, got {version}"
    );
    Ok(format!("{version}.0"))
}

fn build(root: &Path) -> Result<()> {
    let status = Command::new("cargo")
        .current_dir(root)
        .args([
            "build",
            "-p",
            "markraft-app",
            "--release",
            "--locked",
            "--no-default-features",
            "--features",
            "microsoft-store",
        ])
        .status()
        .context("Build the Microsoft Store binary")?;
    ensure!(status.success(), "the Store build failed with {status}");
    Ok(())
}

fn copy_runtime(root: &Path, stage: &Path) -> Result<()> {
    // A release build that links the dynamic MSVC runtime needs these beside the exe.
    let dumpbin = dumpbin()?;
    let output = Command::new(&dumpbin)
        .args(["/dependents"])
        .arg(root.join("target/release/markraft-app.exe"))
        .output()
        .with_context(|| format!("Run {}", dumpbin.display()))?;
    ensure!(output.status.success(), "dumpbin failed");
    let text = String::from_utf8_lossy(&output.stdout).to_ascii_lowercase();
    let needed = ["vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll"];
    if !needed.iter().any(|dll| text.contains(dll)) {
        return Ok(());
    }
    let redist = vc_runtime_dir()?;
    for dll in needed {
        if !text.contains(dll) {
            continue;
        }
        let source = redist.join(dll);
        ensure!(source.is_file(), "missing {}", source.display());
        fs::copy(&source, stage.join(dll))?;
    }
    Ok(())
}

fn makeappx() -> Result<PathBuf> {
    find_sdk_tool("makeappx.exe")
}

fn dumpbin() -> Result<PathBuf> {
    if let Ok(path) = env::var("MARKRAFT_DUMPBIN") {
        return Ok(PathBuf::from(path));
    }
    let vswhere = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap_or_default())
        .join("Microsoft Visual Studio/Installer/vswhere.exe");
    if vswhere.is_file() {
        let output = Command::new(&vswhere)
            .args([
                "-latest",
                "-products",
                "*",
                "-requires",
                "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
                "-find",
                "**/Hostx64/x64/dumpbin.exe",
            ])
            .output()?;
        let found = String::from_utf8_lossy(&output.stdout)
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .to_owned();
        if !found.is_empty() {
            return Ok(PathBuf::from(found));
        }
    }
    bail!("dumpbin.exe was not found")
}

fn vc_runtime_dir() -> Result<PathBuf> {
    let mut versions = Vec::new();
    if let Some(root) = env::var_os("VCToolsRedistDir") {
        versions.extend(crt_dirs(&PathBuf::from(root).join("x64")));
    }
    for install in visual_studio_installs() {
        let redist = install.join("VC/Redist/MSVC");
        let Ok(folders) = fs::read_dir(redist) else {
            continue;
        };
        for folder in folders.filter_map(|entry| entry.ok()) {
            versions.extend(crt_dirs(&folder.path().join("x64")));
        }
    }
    versions.sort();
    versions
        .pop()
        .context("the MSVC redistributable folder was not found")
}

fn crt_dirs(directory: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    entries
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("Microsoft.VC") && name.ends_with(".CRT"))
                && path.join("vcruntime140.dll").is_file()
        })
        .collect()
}

fn visual_studio_installs() -> Vec<PathBuf> {
    let mut installs = Vec::new();
    let vswhere = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap_or_default())
        .join("Microsoft Visual Studio/Installer/vswhere.exe");
    if vswhere.is_file()
        && let Ok(output) = Command::new(&vswhere)
            .args(["-products", "*", "-property", "installationPath"])
            .output()
    {
        installs.extend(
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(PathBuf::from),
        );
    }
    installs
}

fn find_sdk_tool(name: &str) -> Result<PathBuf> {
    let kits = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap_or_default())
        .join("Windows Kits/10/bin");
    let mut versions: Vec<_> = fs::read_dir(&kits)
        .with_context(|| format!("Read {}", kits.display()))?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.join("x64").join(name).is_file())
        .collect();
    versions.sort();
    versions
        .pop()
        .map(|path| path.join("x64").join(name))
        .with_context(|| format!("{name} was not found under {}", kits.display()))
}

fn manifest(identity: &Identity, version: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<Package
  xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
  xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
  xmlns:desktop="http://schemas.microsoft.com/appx/manifest/desktop/windows10"
  xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
  IgnorableNamespaces="uap desktop rescap">
  <Identity Name="{name}" Publisher="{publisher}" Version="{version}" ProcessorArchitecture="x64" />
  <Properties>
    <DisplayName>Markraft</DisplayName>
    <PublisherDisplayName>{publisher_display_name}</PublisherDisplayName>
    <Logo>Assets\StoreLogo.png</Logo>
  </Properties>
  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.18362.0" MaxVersionTested="10.0.26100.0" />
  </Dependencies>
  <Resources>
    <Resource Language="en-us" />
  </Resources>
  <Applications>
    <Application Id="Markraft" Executable="markraft-app.exe" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements
        DisplayName="Markraft"
        Description="Floating Markdown notepad"
        BackgroundColor="transparent"
        Square150x150Logo="Assets\Square150x150Logo.png"
        Square44x44Logo="Assets\Square44x44Logo.png">
        <uap:DefaultTile Wide310x150Logo="Assets\Wide310x150Logo.png" />
      </uap:VisualElements>
      <Extensions>
        <desktop:Extension Category="windows.startupTask" Executable="markraft-app.exe" EntryPoint="Windows.FullTrustApplication">
          <desktop:StartupTask TaskId="MarkraftStartup" Enabled="false" DisplayName="Markraft" />
        </desktop:Extension>
      </Extensions>
    </Application>
  </Applications>
  <Capabilities>
    <Capability Name="internetClient" />
    <rescap:Capability Name="runFullTrust" />
  </Capabilities>
</Package>
"#,
        name = xml(&identity.name),
        publisher = xml(&identity.publisher),
        version = xml(version),
        publisher_display_name = xml(&identity.publisher_display_name),
    )
}

fn xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_version_becomes_a_four_part_package_version() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .to_owned();
        let version = package_version(&root).unwrap();
        assert_eq!(version.matches('.').count(), 3);
        assert!(version.ends_with(".0"));
    }
}
