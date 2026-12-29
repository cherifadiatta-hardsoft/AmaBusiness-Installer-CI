# AmaBusiness Environment Check

Read-only Windows diagnostics used before installation.

## Collected facts

- Windows caption, version, build, product type (workstation/server) and OS architecture via CIM.
- Actual PowerShell process architecture, physical memory and system-drive free space.
- Current administrator membership.
- PostgreSQL Windows services.
- PostgreSQL entries in both 64-bit and 32-bit uninstall registry views.
- `psql.exe` discovery through PATH.

The crate does not install, configure, start, stop, or remove anything. It does not connect to a PostgreSQL server or inspect customer databases.

## Host dependency

On Windows, `inspect_windows()` invokes a fixed, embedded, read-only PowerShell diagnostic script. No user-provided text is interpolated and no downloaded script is executed. PowerShell and CIM availability are prerequisites for this first adapter. If PowerShell exits unsuccessfully, the diagnostic error preserves its exit code and bounded excerpts of standard output and standard error; the embedded script also reports caught PowerShell exceptions to standard error.

On macOS/Linux, the crate compiles and parser/policy tests run, but `inspect_windows()` returns `UnsupportedHost`.

## Test

```sh
cargo test --manifest-path environment-check/Cargo.toml --locked
```

## Known limitations

- PostgreSQL discovery is inventory only; it does not establish server connectivity, validate credentials, inspect data directories or decide compatibility.
- Disk space is measured on the Windows system drive, not a future user-selected installation volume.
- No minimum RAM or disk threshold is enforced until product requirements are formally set.
- Windows Installer v1 accepts only workstation product type (`Win32_OperatingSystem.ProductType = 1`), build 22000 or newer, 64-bit OS and an x64 process. Windows Server product types 2/3 and non-x64 processes are rejected.
- The PowerShell diagnostic requires execution and verification on Windows 11 before production readiness.

## CI validation scope

The GitHub Actions matrix covers Ubuntu 22.04/24.04/26.04, Windows Server 2022/2025, and macOS 15/26 on Intel and Apple Silicon. The parser/policy unit tests run on every matrix entry, including explicit rejection tests for Windows Server product types and non-x64 process architectures.

On Windows runners, an additional integration test calls `inspect_windows()` and checks that the read-only PowerShell/CIM report contains coherent host facts. These are Windows Server runners; they do **not** constitute validation on Windows 11 Desktop.

A passing CI matrix proves the crate builds and the tested diagnostic path works on those runner images only. It does not prove Windows 11 compatibility, PostgreSQL installation/upgrade/uninstall behavior, NSIS packaging, or preservation of real customer data.
