<p align="left">
  <img src="assets/tetherust.svg" alt="tetherust emblem" width="72" height="72" />
</p>

# tetherust

**Current version:** `v0.4.0`

Desktop download manager written in Rust on top of `wget`, built for large files over unstable connections.

<img width="1916" height="1004" alt="Screenshot_20261226_011551" src="https://github.com/user-attachments/assets/351c719b-30a8-4b70-97c6-9f4ceb1ce465" />

## What it does

- Validates a URL before downloading (`wget --spider -S`), shows total file size, filename, and whether the server supports resume, then asks for confirmation.
- Runs `wget -c` in the background and keeps retrying on network/DNS drops without losing progress.
- Supports serial (one at a time) or parallel downloads with a configurable concurrency limit.
- Lets you set an optional per-download speed cap (`MB/s` via `wget --limit-rate`) when adding or live while downloading.
- Lets you reorder queue priority, pause/resume individually or globally, and pick the destination folder per file.
- Saves queue state to disk (`~/.local/share/tetherust/state.json`) so interrupted downloads resume after closing or rebooting.
- Shows live `wget` output per download and writes bounded diagnostic logs to `~/.local/state/tetherust/tetherust.log` (2 MiB auto-rotation, 4 MiB max).
- Includes light (*Parchment*) and dark (*Midnight Roast*) editorial themes, plus English (default) and Spanish UI languages.

## Requirements

- Linux (Wayland or X11)
- `wget` in `PATH`
- Optional: `kdialog` or `zenity` for the native folder picker

## Install

Download a build from [Releases](../../releases):

- **Debian / Ubuntu:** `sudo apt install ./tetherust_<version>_amd64.deb`
- **AppImage:** `chmod +x tetherust-<version>-x86_64.AppImage && ./tetherust-<version>-x86_64.AppImage`
- **Tarball:** extract and run `./tetherust`

## Build from source

```bash
cargo build --release
./target/release/tetherust
```

## Packaging

```bash
./scripts/package.sh
```

Generates the `.tar.gz` binary archive and `.deb` package under `dist/`. Pass `--fetch-appimagetool` to also build the `.AppImage`. Pushing a `v*` git tag runs `.github/workflows/release.yml` and attaches all three artifacts to the GitHub Release.

## License

MIT
