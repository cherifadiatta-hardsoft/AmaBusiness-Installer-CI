//! Read-only Windows host diagnostics for AmaBusiness Installer.

use std::fmt;
use std::process::Command;

pub const WINDOWS_11_MIN_BUILD: u32 = 22_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostgresService { pub name: String, pub status: String }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostgresInstallation {
    pub source: String,
    pub version: Option<String>,
    pub location: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvironmentReport {
    pub os_caption: String,
    pub os_version: String,
    pub os_build: u32,
    /// Win32_OperatingSystem.ProductType: 1 = workstation, 2 = domain controller, 3 = server.
    pub os_product_type: u32,
    pub os_architecture: String,
    pub process_architecture: String,
    pub total_memory_bytes: u64,
    pub system_drive: String,
    pub system_drive_free_bytes: u64,
    pub is_administrator: bool,
    pub postgres_services: Vec<PostgresService>,
    pub postgres_installations: Vec<PostgresInstallation>,
}

impl EnvironmentReport {
    pub fn is_windows_11_or_newer(&self) -> bool { self.os_build >= WINDOWS_11_MIN_BUILD }
    pub fn is_x64(&self) -> bool {
        self.os_architecture.eq_ignore_ascii_case("64-bit")
            && (self.process_architecture.eq_ignore_ascii_case("X64")
                || self.process_architecture.eq_ignore_ascii_case("AMD64"))
    }
    pub fn meets_windows_installer_v1_target(&self) -> bool {
        self.os_product_type == 1 && self.is_windows_11_or_newer() && self.is_x64()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiagnosticError {
    UnsupportedHost,
    PowerShellUnavailable(String),
    PowerShellFailed(String),
    InvalidOutput(String),
    MissingField(&'static str),
}

impl fmt::Display for DiagnosticError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for DiagnosticError {}

const SCRIPT: &str = r##"
$ErrorActionPreference = 'Stop'
try {
$os = Get-CimInstance Win32_OperatingSystem
$computer = Get-CimInstance Win32_ComputerSystem
$drive = $env:SystemDrive
$disk = Get-CimInstance Win32_LogicalDisk -Filter ("DeviceID='{0}'" -f $drive)
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
$isAdmin = $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
Write-Output ("OS_CAPTION|{0}" -f $os.Caption)
Write-Output ("OS_VERSION|{0}" -f $os.Version)
Write-Output ("OS_BUILD|{0}" -f $os.BuildNumber)
Write-Output ("OS_PRODUCT_TYPE|{0}" -f $os.ProductType)
Write-Output ("OS_ARCH|{0}" -f $os.OSArchitecture)
Write-Output ("PROCESS_ARCH|{0}" -f [System.Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture)
Write-Output ("MEMORY_BYTES|{0}" -f $computer.TotalPhysicalMemory)
Write-Output ("SYSTEM_DRIVE|{0}" -f $drive)
Write-Output ("DISK_FREE_BYTES|{0}" -f $disk.FreeSpace)
Write-Output ("IS_ADMIN|{0}" -f $isAdmin)
Get-Service -ErrorAction SilentlyContinue | Where-Object { $_.Name -match '^postgresql' } |
  ForEach-Object { Write-Output ("PG_SERVICE|{0}|{1}" -f $_.Name, $_.Status) }
$roots = @('HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*',
'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*')
foreach ($root in $roots) {
  Get-ItemProperty $root -ErrorAction SilentlyContinue |
    Where-Object { $_.DisplayName -match 'PostgreSQL' } |
    ForEach-Object {
      $v = if ($_.DisplayVersion) { $_.DisplayVersion } else { '' }
      $p = if ($_.InstallLocation) { $_.InstallLocation } else { '' }
      Write-Output ("PG_INSTALL|registry|{0}|{1}" -f $v, $p)
    }
}
$psql = Get-Command psql.exe -ErrorAction SilentlyContinue
if ($psql) { Write-Output ("PG_INSTALL|path||{0}" -f $psql.Source) }
exit 0
} catch {
  [Console]::Error.WriteLine(($_ | Out-String))
  exit 1
}
"##;

pub fn inspect_windows() -> Result<EnvironmentReport, DiagnosticError> {
    if !cfg!(target_os = "windows") { return Err(DiagnosticError::UnsupportedHost); }
    let output = Command::new("powershell.exe")
        .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .output()
        .map_err(|e| DiagnosticError::PowerShellUnavailable(e.to_string()))?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    if !output.status.success() {
        return Err(DiagnosticError::PowerShellFailed(format!(
            "exit_code={:?}; stdout={}; stderr={}",
            output.status.code(),
            diagnostic_excerpt(&stdout),
            diagnostic_excerpt(&stderr),
        )));
    }
    parse_diagnostic_output(&stdout)
}

fn diagnostic_excerpt(value: &str) -> String {
    const MAX_CHARS: usize = 2_000;
    let mut excerpt: String = value.chars().take(MAX_CHARS).collect();
    if value.chars().count() > MAX_CHARS {
        excerpt.push_str("…[truncated]");
    }
    excerpt
}

pub fn parse_diagnostic_output(input: &str) -> Result<EnvironmentReport, DiagnosticError> {
    let (mut caption, mut version, mut build, mut product_type, mut os_arch, mut process_arch) =
        (None, None, None, None, None, None);
    let (mut memory, mut drive, mut free, mut admin) = (None, None, None, None);
    let mut services = Vec::new();
    let mut installations = Vec::new();

    for line in input.lines().map(str::trim).filter(|s| !s.is_empty()) {
        let f: Vec<&str> = line.split('|').collect();
        match f.as_slice() {
            ["OS_CAPTION", v] => caption = Some((*v).to_owned()),
            ["OS_VERSION", v] => version = Some((*v).to_owned()),
            ["OS_BUILD", v] => build = Some(v.parse::<u32>().map_err(|_| DiagnosticError::InvalidOutput(format!("OS_BUILD: {v}")))?),
            ["OS_PRODUCT_TYPE", v] => product_type = Some(number(v, "OS_PRODUCT_TYPE")? as u32),
            ["OS_ARCH", v] => os_arch = Some((*v).to_owned()),
            ["PROCESS_ARCH", v] => process_arch = Some((*v).to_owned()),
            ["MEMORY_BYTES", v] => memory = Some(number(v, "MEMORY_BYTES")?),
            ["SYSTEM_DRIVE", v] => drive = Some((*v).to_owned()),
            ["DISK_FREE_BYTES", v] => free = Some(number(v, "DISK_FREE_BYTES")?),
            ["IS_ADMIN", v] => admin = Some(v.eq_ignore_ascii_case("true")),
            ["PG_SERVICE", n, s] => services.push(PostgresService { name: (*n).into(), status: (*s).into() }),
            ["PG_INSTALL", source, ver, path] => installations.push(PostgresInstallation {
                source: (*source).into(),
                version: if ver.is_empty() { None } else { Some((*ver).into()) },
                location: if path.is_empty() { None } else { Some((*path).into()) },
            }),
            _ => return Err(DiagnosticError::InvalidOutput(line.to_owned())),
        }
    }
    Ok(EnvironmentReport {
        os_caption: caption.ok_or(DiagnosticError::MissingField("OS_CAPTION"))?,
        os_version: version.ok_or(DiagnosticError::MissingField("OS_VERSION"))?,
        os_build: build.ok_or(DiagnosticError::MissingField("OS_BUILD"))?,
        os_product_type: product_type.ok_or(DiagnosticError::MissingField("OS_PRODUCT_TYPE"))?,
        os_architecture: os_arch.ok_or(DiagnosticError::MissingField("OS_ARCH"))?,
        process_architecture: process_arch.ok_or(DiagnosticError::MissingField("PROCESS_ARCH"))?,
        total_memory_bytes: memory.ok_or(DiagnosticError::MissingField("MEMORY_BYTES"))?,
        system_drive: drive.ok_or(DiagnosticError::MissingField("SYSTEM_DRIVE"))?,
        system_drive_free_bytes: free.ok_or(DiagnosticError::MissingField("DISK_FREE_BYTES"))?,
        is_administrator: admin.ok_or(DiagnosticError::MissingField("IS_ADMIN"))?,
        postgres_services: services,
        postgres_installations: installations,
    })
}

fn number(value: &str, field: &'static str) -> Result<u64, DiagnosticError> {
    value.parse().map_err(|_| DiagnosticError::InvalidOutput(format!("{field}: {value}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLE: &str = concat!(
        "OS_CAPTION|Windows 11 Pro\n",
        "OS_VERSION|10.0.22631\n",
        "OS_BUILD|22631\n",
        "OS_PRODUCT_TYPE|1\n",
        "OS_ARCH|64-bit\n",
        "PROCESS_ARCH|X64\n",
        "MEMORY_BYTES|17179869184\n",
        "SYSTEM_DRIVE|C:\n",
        "DISK_FREE_BYTES|100000000000\n",
        "IS_ADMIN|False\n",
        "PG_SERVICE|postgresql-x64-16|Running\n",
        "PG_INSTALL|registry|16.4|C:\\Program Files\\PostgreSQL\\16\n",
        "PG_INSTALL|path||C:\\Program Files\\PostgreSQL\\16\\bin\\psql.exe\n",
    );

    #[test]
    fn parses_system_and_postgres_inventory() {
        let r = parse_diagnostic_output(SAMPLE).unwrap();
        assert_eq!(r.os_build, 22631);
        assert_eq!(r.total_memory_bytes, 17_179_869_184);
        assert_eq!(r.postgres_services.len(), 1);
        assert_eq!(r.postgres_installations.len(), 2);
    }

    #[test]
    fn windows_11_x64_is_supported_and_windows_10_is_not() {
        let r = parse_diagnostic_output(SAMPLE).unwrap();
        assert!(r.meets_windows_installer_v1_target());
        let old = parse_diagnostic_output(&SAMPLE.replace("22631", "19045")).unwrap();
        assert!(!old.meets_windows_installer_v1_target());
    }

    #[test]
    fn server_editions_and_non_x64_processes_are_rejected() {
        let server = parse_diagnostic_output(&SAMPLE.replace("OS_PRODUCT_TYPE|1", "OS_PRODUCT_TYPE|3")).unwrap();
        assert!(!server.meets_windows_installer_v1_target());

        let arm = parse_diagnostic_output(&SAMPLE.replace("PROCESS_ARCH|X64", "PROCESS_ARCH|Arm64")).unwrap();
        assert!(!arm.meets_windows_installer_v1_target());

        let x86_process = parse_diagnostic_output(&SAMPLE.replace("PROCESS_ARCH|X64", "PROCESS_ARCH|X86")).unwrap();
        assert!(!x86_process.meets_windows_installer_v1_target());
    }

    #[test]
    fn postgres_is_optional() {
        let clean = SAMPLE.lines().filter(|l| !l.starts_with("PG_")).collect::<Vec<_>>().join("\n");
        let r = parse_diagnostic_output(&clean).unwrap();
        assert!(r.postgres_services.is_empty());
        assert!(r.postgres_installations.is_empty());
    }

    #[test]
    fn malformed_and_incomplete_reports_are_rejected() {
        assert!(parse_diagnostic_output("OS_CAPTION|Windows").is_err());
        assert!(parse_diagnostic_output(&SAMPLE.replace("OS_PRODUCT_TYPE|1\n", "")).is_err());
        assert!(parse_diagnostic_output(&SAMPLE.replace("22631", "unknown")).is_err());
    }
}

// Exercise the real, read-only PowerShell/CIM adapter on GitHub-hosted Windows.
// This validates the Windows Server runner environment, not Windows 11 Desktop.
#[cfg(all(test, target_os = "windows"))]
mod windows_host_integration_tests {
    use super::*;

    #[test]
    fn inspect_windows_returns_a_coherent_read_only_host_report() {
        let report = inspect_windows()
            .expect("Windows PowerShell/CIM diagnostics should execute on the Windows runner");

        assert!(!report.os_caption.trim().is_empty());
        assert!(!report.os_version.trim().is_empty());
        assert!(report.os_build > 0);
        assert!([1, 2, 3].contains(&report.os_product_type));
        assert!(!report.os_architecture.trim().is_empty());
        assert!(!report.process_architecture.trim().is_empty());
        assert!(report.total_memory_bytes > 0);
        assert!(!report.system_drive.trim().is_empty());
        assert!(report.system_drive_free_bytes > 0);
    }
}
