# Argivox

Argivox is a Linux system monitor built with Rust and GTK4.

## Installation

> **Testing note:** Argivox has currently been tested only on Fedora Workstation 45 (x86_64) with GNOME 51.2 on Wayland. Compatibility with other systems has not yet been verified.

Choose one installation method. If you installed the tar.gz version, remove it before switching to the RPM so the local launcher does not override the system launcher.

### Fedora 45 RPM

[Download the RPM](https://github.com/Ndaru244/argivox/releases/download/v0.2.0/argivox-0.2.0-1.fc45.x86_64.rpm) and run this command as an administrator from the download folder. DNF installs the required dependencies.

```sh
dnf install ./argivox-0.2.0-1.fc45.x86_64.rpm
```

Open Argivox from the application menu or run `argivox`. To uninstall, run `dnf remove argivox` as an administrator.

<details>
<summary>Verify the RPM signature and checksum (optional)</summary>

If the system requires signature checks for local packages, complete these steps before installation. Save the [SHA-256 checksum](https://github.com/Ndaru244/argivox/releases/download/v0.2.0/argivox-0.2.0-1.fc45.x86_64.rpm.sha256) and [public key](https://github.com/Ndaru244/argivox/releases/download/v0.2.0/argivox-public.asc) in the same folder as the RPM.

```sh
sha256sum -c argivox-0.2.0-1.fc45.x86_64.rpm.sha256 &&
gpg --show-keys --fingerprint argivox-public.asc
```

Continue only if the checksum passes and the full fingerprint matches the trusted signing key.

2400 7569 9BB2 079A 834A 194E 8EB6 8DCA 20F4 4A81

Run the following commands as an administrator. Importing the key adds it to the system RPM trust database.

```sh
rpmkeys --import argivox-public.asc &&
rpmkeys --checksig --verbose argivox-0.2.0-1.fc45.x86_64.rpm
```

Check that the signature and digests are valid before running the installation command above.

</details>

### Manual installation without root access

The 0.2.0 archive contains a dynamically linked x86_64 binary. It requires GTK 4.12 or later and compatible system libraries. The installer runs under your account without root access.

Download the .tar.gz archive and its .sha256 file from [GitHub Releases](https://github.com/Ndaru244/argivox/releases). Save both in the same directory and run the following commands there.

```sh
sha256sum -c argivox-0.2.0.tar.gz.sha256 &&
tar -xzf argivox-0.2.0.tar.gz &&
cd argivox-0.2.0 &&
./install.sh
```

Open Argivox from the application menu or run `~/.local/bin/argivox`. Keep the extracted folder for removal.

#### Remove or upgrade a manual installation

Run `./install.sh uninstall` from the extracted folder for the installed version. The uninstaller checks each file against the original package before removing it. Remove the current version before installing an update. The installer refuses to overwrite existing files.

### Test coverage

The 0.2.0 tar.gz was installed, tested manually, and removed. The manual test covered launching from the application menu, the Overview, Apps, and Processes views, search, sorting, End Process, minimizing and restoring the window, and closing it. The 0.2.0 RPM was installed through DNF, and its signature, checksum, and installed files were verified.

| Component | Test environment |
| --- | --- |
| OS and kernel | Fedora Workstation 45 x86_64, Linux 7.3.9-300.fc45.x86_64 |
| Desktop | GNOME 51.2 on Wayland |
| Runtime | GTK 4.24.2, glibc 2.44 |
| CPU and memory | AMD Ryzen 7 7445HS, 16 GiB RAM |
| GPUs | AMD Radeon 740M and NVIDIA GeForce RTX 3050 Laptop |

GPU sensor accuracy, extended sessions, KDE Plasma, X11, ARM, and other distributions remain unverified.

### What the app shows

- **Overview** — System graphs and a list of apps ranked by CPU or memory usage.
- **Apps** — Resource usage grouped by application, with search by name or PID.
- **Processes** — A sortable process list with search, tree view, pinned processes, and process details.
- **Hardware** — CPU, memory, GPU, disk, network, and battery data, where available.
- **Compact Mode** — A smaller window with horizontal and vertical layouts.
- **Settings** — Theme, display density, graph range, and refresh intervals of 1, 2, or 5 seconds.

Limits: process action is End Process (SIGTERM) on own processes only. No per-process network, disk I/O, or GPU data. CPU temperature: k10temp, coretemp, zenpower only.

## Contributing

### Build and run

Building Argivox on Linux requires Git, stable Rust 1.95 or later with Cargo, a C compiler and linker, pkg-config, and GTK 4.12 or later with development files (gtk4-devel on Fedora). Install rustfmt to check formatting.

```sh
git clone https://github.com/Ndaru244/argivox.git
cd argivox
cargo check --locked --all-targets
cargo run --locked
```

### Before submitting changes

Close the application, then run these checks from the repository root.

```sh
cargo fmt --check
cargo test --locked --all-targets
```

For a code change, push a branch to your fork and open a pull request. Describe the change, how you tested it, and any checks you skipped. Include a screenshot for visible UI changes.

For a bug report, include steps to reproduce it, expected and actual behavior, distribution, CPU architecture, desktop environment, display server, and GTK version. Remove personal details from logs. [Open an issue](https://github.com/Ndaru244/argivox/issues).

For a compatibility report on other systems or hardware, run Argivox, check each view, and open an issue with: distribution and release, kernel, CPU architecture, desktop environment, display server, GTK version, CPU and GPU model, results, and untested items. Remove personal details.

### Prepare a release

Use Fedora 45 x86_64 with stable Rust, Cargo, rustfmt, GTK4 development files, rpm-build, rpm-sign, GnuPG, desktop-file-utils, ShellCheck, GNU tar, and Fastfetch.

1. Run `fastfetch --logo none -s os:kernel:de:cpu:gpu:memory`. Record the display backend and GTK version separately. Exclude account names and hostnames. Update the version in Cargo.toml and check the version, download links, and test coverage in README.md and docs/index.html.
2. Run `cargo fmt --check` and `./packaging/release.sh`. The script checks the build target, runs Cargo checks and tests, builds with the locked dependencies, validates the desktop entry, and runs ShellCheck. The maintainer’s GPG key signs the RPM. The script verifies the signature against the exported public key in a temporary RPM database before writing the RPM, unsigned tar.gz archive, public key, and SHA-256 checksums to `dist/`.
3. Test the installation in a clean account. Launch from the application menu, check Overview, search and sort processes, minimize and restore the window, then uninstall. Describe the results and any untested scenarios in the release notes.
4. After approval, create a [GitHub Release](https://github.com/Ndaru244/argivox/releases) with a tag matching the Cargo version prefixed with `v`. Attach argivox-public.asc, both packages, and both checksum files for that version from `dist/`. Changes under `docs/` deploy through GitHub Actions after checks pass on main. Verify the download links after deployment.

## License

[MIT License](LICENSE) © 2026 Ndaru244.
