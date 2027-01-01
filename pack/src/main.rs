//! Builds the Windows app package: `cargo run -p pack`.
//!
//! 1. Builds roadmap.exe (release).
//! 2. Puts it in dist/Roadmap with the themes' fonts. WinUI itself isn't included: the package asks for the
//!    Windows App Runtime, which Windows shares between apps.
//! 3. Draws the Start menu and taskbar icons from data/icon.svg, writes the package
//!    manifest and the resource index, and packs it all: dist/Roadmap-<version>.msix.
//! 4. Signs the package with a "CN=JawadArts" certificate kept in the current user's
//!    certificate store (made the first time) and writes it to dist/Roadmap.cer, which
//!    a computer has to trust once before it installs the package.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const PUBLISHER: &str = "CN=JawadArts";
const PUBLISHER_NAME: &str = "JawadArts";
const PACKAGE_NAME: &str = "JawadArts.Roadmap";
/// The Windows App Runtime that windows-reactor is made for, or a newer 2.x.
const RUNTIME: &str = "Microsoft.WindowsAppRuntime.2";
const RUNTIME_VERSION: &str = "2.6.4.0";

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    let sdk = windows_sdk();
    let version = app_version(&root);

    run(Command::new(env!("CARGO")).args(["build", "--release", "-p", "roadmap"]).current_dir(&root));

    let dist = root.join("dist");
    let stage = dist.join("Roadmap");
    let _ = fs::remove_dir_all(&stage);
    fs::create_dir_all(&stage).unwrap();
    copy(&root.join("target/release/roadmap.exe"), &stage.join("roadmap.exe"));
    // The themes' fonts: the controls read them from beside the exe.
    copy_dir(&root.join("data/fonts"), &stage.join("fonts"));

    // Icons. The resource index (resources.pri) lets Windows pick the size it needs, and the
    // "unplated" ones are drawn on the taskbar and in the Start menu without a coloured plate.
    // It is made in a folder of its own so it only indexes the icons.
    let svg = fs::read_to_string(root.join("data/icon.svg")).unwrap();
    let res = dist.join("pri");
    let _ = fs::remove_dir_all(&res);
    let assets = res.join("Assets");
    fs::create_dir_all(&assets).unwrap();
    let draw = |name: &str, px: u32, margin: f64| {
        // A margin is a share of the picture left empty on each side.
        let pad = 128.0 * margin / (1.0 - 2.0 * margin);
        let padded = svg.replacen(
            r#"viewBox="0 0 128 128""#,
            &format!(r#"viewBox="{} {} {} {}""#, -pad, -pad, 128.0 + 2.0 * pad, 128.0 + 2.0 * pad),
            1,
        );
        fs::write(assets.join(name), png(&padded, px)).unwrap();
    };
    for (scale, k) in [(100, 1), (200, 2)] {
        draw(&format!("Square44x44Logo.scale-{scale}.png"), 44 * k, 0.0);
        draw(&format!("Square150x150Logo.scale-{scale}.png"), 150 * k, 0.17);
        draw(&format!("StoreLogo.scale-{scale}.png"), 50 * k, 0.0);
    }
    for size in [16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96, 256] {
        draw(&format!("Square44x44Logo.targetsize-{size}.png"), size, 0.0);
        draw(&format!("Square44x44Logo.targetsize-{size}_altform-unplated.png"), size, 0.0);
        draw(&format!("Square44x44Logo.targetsize-{size}_altform-lightunplated.png"), size, 0.0);
    }
    let manifest = manifest(&version);
    fs::write(res.join("AppxManifest.xml"), &manifest).unwrap();
    let makepri = sdk.join("makepri.exe");
    quiet(Command::new(&makepri).args(["createconfig", "/cf"]).arg(res.join("priconfig.xml")).args(["/dq", "en-US", "/pv", "10.0.0", "/o"]));
    quiet(Command::new(&makepri)
        .args(["new", "/pr"])
        .arg(&res)
        .arg("/cf")
        .arg(res.join("priconfig.xml"))
        .arg("/mn")
        .arg(res.join("AppxManifest.xml"))
        .arg("/of")
        .arg(res.join("resources.pri"))
        .arg("/o"));
    copy_dir(&assets, &stage.join("Assets"));
    copy(&res.join("resources.pri"), &stage.join("resources.pri"));
    fs::write(stage.join("AppxManifest.xml"), &manifest).unwrap();
    let _ = fs::remove_dir_all(&res);

    let size: u64 = walk(&stage).iter().map(|f| f.metadata().map_or(0, |m| m.len())).sum();
    println!("app folder: {:.1} MB", size as f64 / 1e6);

    let out = dist.join(format!("Roadmap-{}.msix", version.strip_suffix(".0").unwrap()));
    quiet(Command::new(sdk.join("makeappx.exe")).args(["pack", "/o", "/d"]).arg(&stage).arg("/p").arg(&out));

    let thumbprint = certificate(&dist.join("Roadmap.cer"));
    quiet(Command::new(sdk.join("signtool.exe"))
        .args(["sign", "/q", "/fd", "SHA256", "/s", "My", "/sha1", &thumbprint])
        .arg(&out));
    fs::write(
        dist.join("Trust-Certificate.cmd"),
        concat!(
            "@echo off\r\n",
            "rem Trusts the certificate Roadmap's package is signed with, on this computer (asks for admin).\r\n",
            "cd /d \"%~dp0\"\r\n",
            "powershell -NoProfile -Command \"Start-Process certutil -Verb RunAs -Wait -ArgumentList ",
            "('-addstore TrustedPeople ' + [char]34 + (Resolve-Path Roadmap.cer).Path + [char]34)\"\r\n",
        ),
    )
    .unwrap();
    println!("{} ({:.1} MB)", out.display(), out.metadata().map_or(0, |m| m.len()) as f64 / 1e6);
}

/// The package manifest. Writes to %APPDATA% are not redirected into the package's own
/// folder (unvirtualizedResources), so the installed app keeps its roadmaps in
/// %APPDATA%\Roadmap, the same place as a development build.
fn manifest(version: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<Package
  xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
  xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
  xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
  xmlns:desktop6="http://schemas.microsoft.com/appx/manifest/desktop/windows10/6"
  IgnorableNamespaces="uap rescap desktop6">
  <Identity Name="{PACKAGE_NAME}" Publisher="{PUBLISHER}" Version="{version}" ProcessorArchitecture="x64" />
  <Properties>
    <DisplayName>Roadmap</DisplayName>
    <PublisherDisplayName>{PUBLISHER_NAME}</PublisherDisplayName>
    <Description>A live, interactive roadmap builder for any project.</Description>
    <Logo>Assets\StoreLogo.png</Logo>
    <desktop6:FileSystemWriteVirtualization>disabled</desktop6:FileSystemWriteVirtualization>
    <desktop6:RegistryWriteVirtualization>disabled</desktop6:RegistryWriteVirtualization>
  </Properties>
  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.19041.0" MaxVersionTested="10.0.26100.0" />
    <PackageDependency Name="{RUNTIME}" MinVersion="{RUNTIME_VERSION}" Publisher="CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US" />
  </Dependencies>
  <Resources>
    <Resource Language="en-us" />
  </Resources>
  <Applications>
    <Application Id="Roadmap" Executable="roadmap.exe" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements
        DisplayName="Roadmap"
        Description="A live, interactive roadmap builder for any project."
        BackgroundColor="transparent"
        Square150x150Logo="Assets\Square150x150Logo.png"
        Square44x44Logo="Assets\Square44x44Logo.png" />
    </Application>
  </Applications>
  <Capabilities>
    <rescap:Capability Name="runFullTrust" />
    <rescap:Capability Name="unvirtualizedResources" />
  </Capabilities>
</Package>
"#
    )
}

/// The app's version from the root Cargo.toml, as the four numbers a package needs.
fn app_version(root: &Path) -> String {
    let toml = fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let v = toml
        .lines()
        .find_map(|l| l.trim().strip_prefix("version = \"")?.strip_suffix('"').map(str::to_string))
        .expect("version in Cargo.toml");
    let mut parts: Vec<&str> = v.split(['.', '-', '+']).take(3).collect();
    parts.resize(3, "0");
    format!("{}.0", parts.join("."))
}

/// The newest Windows SDK tools folder that has makeappx, makepri and signtool.
fn windows_sdk() -> PathBuf {
    let kits = PathBuf::from(std::env::var_os("ProgramFiles(x86)").unwrap()).join("Windows Kits/10/bin");
    let mut found: Vec<PathBuf> = fs::read_dir(&kits)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("x64"))
        .filter(|p| ["makeappx.exe", "makepri.exe", "signtool.exe"].iter().all(|t| p.join(t).exists()))
        .collect();
    found.sort();
    found.pop().expect("the Windows SDK (makeappx, makepri, signtool)")
}

/// The thumbprint of the signing certificate, made in the current user's store the first
/// time. Its public part is written to `cer`.
fn certificate(cer: &Path) -> String {
    let script = format!(
        r#"$ErrorActionPreference = 'Stop'
$c = Get-ChildItem Cert:\CurrentUser\My | Where-Object {{ $_.Subject -eq '{PUBLISHER}' -and $_.NotAfter -gt (Get-Date) -and $_.HasPrivateKey }} | Sort-Object NotAfter | Select-Object -Last 1
if (-not $c) {{
  $c = New-SelfSignedCertificate -Type Custom -Subject '{PUBLISHER}' -KeyUsage DigitalSignature -FriendlyName 'Roadmap package signing' -CertStoreLocation Cert:\CurrentUser\My -NotAfter (Get-Date).AddYears(10) -TextExtension @('2.5.29.37={{text}}1.3.6.1.5.5.7.3.3', '2.5.29.19={{text}}')
}}
Export-Certificate -Cert $c -FilePath '{}' -Force | Out-Null
$c.Thumbprint"#,
        cer.display()
    );
    let out = Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", &script]).output().expect("run powershell");
    assert!(out.status.success(), "certificate: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn run(cmd: &mut Command) {
    let status = cmd.status().unwrap_or_else(|e| panic!("{cmd:?}: {e}"));
    assert!(status.success(), "{cmd:?} failed");
}

/// Runs a tool and shows what it said only when it fails (makeappx names every file it packs).
fn quiet(cmd: &mut Command) {
    let out = cmd.output().unwrap_or_else(|e| panic!("{cmd:?}: {e}"));
    if !out.status.success() {
        print!("{}", String::from_utf8_lossy(&out.stdout));
        eprint!("{}", String::from_utf8_lossy(&out.stderr));
        panic!("{cmd:?} failed");
    }
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to.parent().unwrap()).unwrap();
    fs::copy(from, to).unwrap_or_else(|e| panic!("copy {}: {e}", from.display()));
}

fn copy_dir(from: &Path, to: &Path) {
    for f in walk(from) {
        copy(&f, &to.join(f.strip_prefix(from).unwrap()));
    }
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() { out.extend(walk(&p)) } else { out.push(p) }
    }
    out
}

/// `svg` drawn as a PNG, `px` by `px`.
fn png(svg: &str, px: u32) -> Vec<u8> {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default(), &usvg::Resolvers::default()).expect("data/icon.svg");
    let mut out = tiny_skia::Pixmap::new(px, px).unwrap();
    let k = px as f32 / tree.size().width();
    resvg::render(&tree, tiny_skia::Transform::from_scale(k, k), &mut out.as_mut());
    out.encode_png().unwrap()
}
