# AmaBusiness Installer CI Laboratory

This repository is a deliberately limited, public CI laboratory for the read-only environment diagnostic used by the AmaBusiness native installer.

It is kept separate from the private AmaBusiness application repository. It does not contain the AmaBusiness business core, application source, customer data, cloud configuration, credentials, or production installer packages.

## Scope

- Rust crate: `environment-check`
- Read-only Windows host inventory through a fixed PowerShell/CIM script, including workstation/server and process-architecture distinction
- Parser and Windows installer target-policy unit tests
- GitHub Actions validation on Linux, Windows Server, and macOS runners

## Run locally

```sh
cargo test --manifest-path environment-check/Cargo.toml --locked
```

On non-Windows hosts, the crate compiles and its parser/policy tests run. The Windows host adapter returns `UnsupportedHost` outside Windows.

## CI matrix

The workflow tests:

- Ubuntu 22.04, 24.04, and 26.04
- Windows Server 2022 and 2025
- macOS 15 and 26 on Apple Silicon and Intel

On Windows runners, an integration test executes the read-only PowerShell/CIM adapter and checks the resulting host report. Target-policy tests require workstation product type, Windows build 22000 or newer, x64 OS and x64 process. Windows Server is not Windows 11 Desktop.

## Important validation limits

A successful CI run demonstrates only that the crate builds and that the tested diagnostic path works on the listed GitHub-hosted runner images. It does not prove Windows 11 Desktop compatibility, PostgreSQL installation or upgrade behavior, NSIS packaging, or preservation of real customer data.

PostgreSQL discovery is inventory only. The diagnostic does not connect to PostgreSQL, validate credentials, inspect customer databases, or modify services or installed software.

## Source and usage

This repository is public for CI execution and technical inspection. The source remains proprietary and is not licensed for reuse, redistribution, or modification. See [LICENSE](LICENSE).

The complete AmaBusiness application and business core remain in a separate private repository.
