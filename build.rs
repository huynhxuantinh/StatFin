use std::{env, path::PathBuf, process::Command};

fn main() {
    for file in [
        "CpuTemperature.csproj",
        "Program.cs",
        "SensorTask.cs",
        "LaptopSensors.cs",
        "HardwareSensors.cs",
        "packages.lock.json",
    ] {
        println!("cargo:rerun-if-changed=sensors/{file}");
    }
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    // Cargo versions differ in the number of directories below <profile>/build.
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo OUT_DIR"));
    println!("cargo:rerun-if-changed=packaging/StatFin.ico");
    println!("cargo:rerun-if-changed=packaging/monitor.rc");
    let sdk = PathBuf::from(env::var_os("ProgramFiles(x86)").expect("Program Files (x86)"))
        .join(r"Windows Kits\10\bin");
    let rc = std::fs::read_dir(sdk)
        .expect("Windows SDK")
        .flatten()
        .map(|entry| entry.path().join(r"x64\rc.exe"))
        .filter(|path| path.is_file())
        .max()
        .expect("Windows SDK rc.exe");
    let resource = out.join("monitor.res");
    let status = Command::new(rc)
        .current_dir("packaging")
        .args(["/nologo", "/fo"])
        .arg(&resource)
        .arg("monitor.rc")
        .status()
        .expect("Run resource compiler");
    assert!(status.success(), "Failed to compile monitor.rc");
    println!("cargo:rustc-link-arg-bin=overlay={}", resource.display());

    let dest = out
        .ancestors()
        .find(|dir| dir.file_name().is_some_and(|name| name == "build"))
        .and_then(|dir| dir.parent())
        .expect("Cargo profile")
        .join("sensors");
    let mut dotnet = Command::new("dotnet");
    if let Some(home) = env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .and_then(|p| p.parent().map(|d| d.join("dotnet")))
    {
        dotnet.env("DOTNET_CLI_HOME", &home);
        if env::var_os("NUGET_PACKAGES").is_none() {
            dotnet.env("NUGET_PACKAGES", home.join("packages"));
        }
    }
    let status = dotnet
        .env("DOTNET_CLI_TELEMETRY_OPTOUT", "1")
        .args([
            "publish",
            "sensors/CpuTemperature.csproj",
            "-c",
            "Release",
            "--no-self-contained",
            "-p:RestoreLockedMode=true",
            "-o",
        ])
        .arg(dest)
        .status()
        .expect("Install .NET SDK 10 to build CpuTemperature");
    assert!(status.success(), "Failed to publish CpuTemperature");
}
