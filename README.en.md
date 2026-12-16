# Resolvr

**[Español](README.md)** | [Català](README.ca.md) | English

A Windows application written in Rust to easily view and change the DNS servers (primary and secondary) of your network adapters. It includes a graphical interface and a command line in a single executable.

<p align="center">
  <img src="docs/screenshot-en.png" alt="Resolvr graphical interface">
</p>

## Features

- Shows the current DNS configuration of each adapter (manual or automatic via DHCP).
- Lets you enter custom DNS servers or use quick profiles: Cloudflare, Google and Quad9.
- Restores the default DNS (automatic/DHCP).
- Lists all adapters on the machine (Wi-Fi, Ethernet, virtual…).
- Graphical interface with light/dark theme that follows Windows.

## Download

Download the latest executable from [Releases](https://github.com/sergi-learns-devops/resolvr/releases) (`resolvr-windows-x64.zip`), unzip it and run `resolvr.exe`. No installation required.

> Since it is not signed, Windows SmartScreen may warn about an unknown publisher: choose "More info" → "Run anyway".

## Requirements

- Windows 10 or 11.
- [Rust](https://www.rust-lang.org/tools/install) to build.
- **Administrator permissions** to change DNS. Viewing does not need them.

## Build

```powershell
cargo build --release
```

The executable is written to `target\release\resolvr.exe`.

## Usage

### Graphical interface

Run `resolvr.exe` with no arguments. Pick the adapter, type the DNS servers (or click a profile) and press **Aplicar DNS** (Apply DNS). If you did not open the app as administrator, use the **Reiniciar como administrador** (Restart as administrator) button.

### Terminal

Open PowerShell **as administrator** for commands that modify the configuration.

| Command | Description |
|---|---|
| `resolvr show` | Shows the DNS of active physical adapters |
| `resolvr show --all` | Includes virtual and disconnected adapters |
| `resolvr adapters` | Lists all adapters with status, type, mode and DNS |
| `resolvr profiles` | Lists the predefined profiles |
| `resolvr set <profile>` | Applies a profile: `cloudflare`, `google` or `quad9` |
| `resolvr set <primary> [secondary]` | Applies manual DNS servers (IPv4) |
| `resolvr reset` | Restores automatic DNS (DHCP) |

All commands that change the configuration accept `-i`/`--adapter` to pick a specific adapter, by name or by interface index. If two adapters share the same name, the name is rejected and the index must be used. Without `-i`, they act on all active physical adapters.

### Examples

```powershell
resolvr show
resolvr set cloudflare
resolvr set 1.1.1.1 1.0.0.1 -i "Wi-Fi"
resolvr reset -i "Ethernet"
```

## Profiles

| Profile | Primary | Secondary |
|---|---|---|
| cloudflare | 1.1.1.1 | 1.0.0.1 |
| google | 8.8.8.8 | 8.8.4.4 |
| quad9 | 9.9.9.9 | 149.112.112.112 |

## Notes

- Only IPv4 DNS is managed. `reset` returns the adapter to automatic, which also clears any manual IPv6 DNS it had.
- Invalid DNS addresses are rejected (`0.0.0.0`, broadcast, multicast, reserved and link-local `169.254.0.0/16`), as well as a secondary equal to the primary. Loopback (`127.0.0.1`) is accepted on purpose, for a local resolver.
- The interface language follows Windows: Spanish if Windows is in Spanish and English for any other language. It can be forced with the environment variable `RESOLVR_LANG=es` or `RESOLVR_LANG=en`.
- Internally it uses the system PowerShell (absolute path in System32).

## Tests

```powershell
cargo test
```

## License

MIT. See [LICENSE](LICENSE).
