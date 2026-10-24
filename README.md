# UnitPin

Monitor and control the systemd services you care about from the tray.

<p align="center">
  <img src="docs/assets/tray_icon.png" alt="UnitPin tray icon" width="220">
  <img src="docs/assets/tray_icon_dropdown.png" alt="UnitPin tray dropdown" width="220">
  <img src="docs/assets/services_window.png" alt="UnitPin services window" width="520">
</p>

UnitPin is a small Linux desktop utility for pinned services: sync tools,
backup jobs, VPNs, local servers, and similar user or system services. It is not
a full systemd administration UI.

## Features

- StatusNotifier/AppIndicator tray menu.
- Aggregate health icon for pinned services, updated live when a service
  changes state, including changes made outside UnitPin (e.g. `systemctl`).
- Pinned-first GTK services window.
- Searchable all-services pin picker.
- Pin, unpin, start, stop, and restart services.

## Requirements

- Linux with systemd.
- `systemctl`.
- GTK 4 runtime.
- A StatusNotifier/AppIndicator host.

GNOME may require an AppIndicator/KStatusNotifier extension.

## Install

Build requirements:

- Rust stable toolchain.
- GTK 4 development libraries.
- `make`.

Ubuntu/Debian setup:

```sh
sudo apt update
sudo apt install -y curl build-essential pkg-config libgtk-4-dev
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustup default stable
```

Install for the current user:

```sh
make install-user
```

Start UnitPin from your desktop launcher or run:

```sh
unitpin
```

Optional autostart:

```sh
make autostart
make uninstall-autostart
```

Uninstall the user install:

```sh
make uninstall-user
```

## Usage

Open `Services` from the tray menu to manage pinned units and search for new
services to pin.

Useful development commands:

```sh
make verify
make run-indicator
cargo run -- pin --scope user onedrive.service
cargo run -- pins
cargo test --test watch_live -- --ignored   # needs a systemd user session
```

## Limitations

- Tray behavior depends on the desktop tray host.
- Per-service tray menu status uses text markers because menu item icons are not
  reliable across tray hosts.
- Service state and actions currently shell out to `systemctl`.
- System service actions may require polkit.
- Live updates rely on systemd's D-Bus signals; if a bus is unavailable,
  UnitPin falls back to checking every 60 seconds.
- The services window refreshes on external changes only in the Pinned view.
- Logs/details are planned but not implemented yet.

See [ROADMAP.md](ROADMAP.md) for planned work.
