# AGENTS.md

Guidelines for working on the **tetherust** repository.

## Language & Repository Conventions

- **English first:** Keep all source code, comments, documentation (`README.md`, `AGENTS.md`), logs, error messages, and default UI strings in English.
- **UI localization:** When modifying user-facing UI text, keep both English (default) and Spanish entries in sync in `src/i18n.rs`.

## UI & Desktop Integration

- **Live UI preview:** Whenever making visual or UI changes, build and launch the app at the end so the user can inspect it live.
- **Wayland / X11 taskbar & launcher integration:** Preserve all of the following when touching window setup, icons, or packaging:
  - `.with_app_id("tetherust")` in `src/main.rs` (required for Wayland/X11 taskbar matching against `tetherust.desktop`).
  - `assets/tetherust.desktop` with `Icon=tetherust` and `StartupWMClass=tetherust`.
  - Both icon assets (`assets/tetherust.svg` installed to `hicolor/scalable/apps` and `assets/tetherust.png` `256x256` installed to `hicolor/256x256/apps` and AppImage root). If `assets/tetherust.svg` changes, regenerate `assets/tetherust.png`.
  - The `DEBIAN/postinst` and `DEBIAN/postrm` icon/desktop cache refresh hooks in `scripts/package.sh`.

## Testing, Versioning, Builds & Releases

- **Verification:** Always run `cargo test` after code changes.
- **Ask before building packages or releasing:** Once changes are ready and reviewed, **always ask the user** before proceeding with release steps:
  1. Confirm the changes look good and ask whether to bump the version and build the release packages.
  2. Ask whether to also publish a GitHub Release via `gh`.
- **Versioning (when confirmed):**
  - Bump `version` in `Cargo.toml`.
  - Update `**Current version:** \`vX.Y.Z\`` in `README.md`.
- **Release builds (when confirmed):**
  - Run `cargo test`.
  - Run `./scripts/package.sh` (pass `--fetch-appimagetool` when building the `.AppImage` as well).
- **GitHub Releases (only when requested/confirmed):**
  - Publish with `gh release create vX.Y.Z` attaching the `.tar.gz`, `.deb`, and `.AppImage` artifacts from `dist/`.
  - Sync tags locally with `git fetch --tags`.

## Commits

- Always suggest a commit message in **Conventional Commits** format (`feat(...)`, `fix(...)`, `docs(...)`, `chore(...)`, etc.) accurately reflecting the changes made.
