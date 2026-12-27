# Changelog

All notable changes to MirrorMan will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.7.0] - 2026-12-27

### Added
- `SortMode` enum and `MirrorManager::sort_by()` to persist active sort order across fetch, speed test, and availability operations.
- Separate `availability_latency` field on `Mirror` so HEAD availability probes no longer overwrite `core.db` download speeds.
- `RepoConfig::load_pacman_conf_str()`, `validate_repo_name()`, and `update_custom_repository()` so custom repositories persist across restarts with inline remove support.
- `log_viewer::read_pacman_log()` to distinguish unreadable logs from empty logs in Transaction History.
- Inline per-row `gtk4::Switch` controls for mirrors keyed by URL, plus overflow `MenuButton` for bulk and utility actions.
- Highlighted side-by-side mirrorlist diff preview with added/removed counts.
- Contextual `adw::StatusPage` empty and error states across mirror list, search, and transaction history views.
- Explicit accessible labels for icon-only buttons and switches, plus `i18n` initialization in `mirrorman-dev`.
- Modular GUI architecture: `state.rs`, `mirror_view.rs`, `dialogs.rs`, `pacman_settings.rs`, and `main.rs`.

### Fixed
- **Issue #3**: Mirror sort order no longer resets to Speed after running Test & Rank.
- Wrong mirror toggled when searching (eliminated filtered-index vs unfiltered-index mismatch).
- `test_all_speeds_concurrent` now rejects non-2xx HTTP responses instead of timing error pages as fast mirrors.
- `add_iran_mirrors` now deduplicates mirrors on repeated clicks.
- `HelperClient` no longer falls back to `pkexec` when the D-Bus helper returns `AccessDenied` or explicit command errors (prevents double auth prompts).
- `mirrorman-helper` now backs up `/etc/pacman.conf` to `/etc/pacman.conf.backup` before overwriting and enforces the `clean-cache` polkit action for `-Sc`.
- `pacman_settings.rs` no longer blocks the GTK main thread with `systemctl`, no longer silently ignores save errors, and tests the real `PacmanConfig::from_str` parser.
- `MirrorTemplate` now rejects path traversal and control characters in profile names; Templates dialog refreshes in-place with error feedback.
- Hardcoded `USER_AGENT` version replaced with `env!("CARGO_PKG_VERSION")`.
- Broken logo paths in `README.md` (`data/` -> `assets/data/`).
- Removed dead Cancel button in Sync dialog, duplicate modal+toast on copy, conflicting window size calls, and `destructive-action` styling on Update System.

### Changed
- Replaced colon-delimited `mpsc` string IPC and 100ms polling with typed `async_channel::Sender<AppEvent>` and `glib::spawn_future_local`.
- Network I/O for fetching mirrors no longer holds the `MirrorManager` mutex.
- Full Libadwaita UI revamp: adaptive `NavigationSplitView` with dedicated **Mirrors**, **Repositories**, and **Maintenance** views, live mirror summary strip, and semantic light/dark-safe CSS pills.
- Bumped workspace version to 0.7.0 across all crates, `PKGBUILD`, and metainfo.

## [0.6.0] - 2026-09-16

### Added
- **Developer CLI Mirror Management (`mirrorman-dev`)**:
  - Added standalone GTK4 / Libadwaita GUI application (`mirrorman-dev`) adhering to GNOME HIG.
  - Added support for detecting and configuring mirrors for Python (`pip`), Node.js (`npm`), Rust (`cargo`), Go (`GOPROXY`), Ruby (`gem`), and PHP (`composer`).
  - Integrated curated mirror registry data based on Mirava Organization and official global registries.
  - Added multi-threaded concurrent latency/speed benchmark engine for candidate endpoints.
  - Added `mirrorman-cli dev [scan|list|test|set|reset|auto]` subcommands for headless automation and terminal workflows.
  - Added custom developer app SVG icon and desktop launcher.
  - Added KDE Plasma (Breeze) icon compatibility for mirror speed test action button.

### Changed
- Bumped workspace version to 0.6.0 across all crates, PKGBUILD, man page, and metainfo.

## [0.5.3] - 2026-08-28

### Added
- **Core HTTP Caching & Offline Fallback** — Arch Linux mirror status JSON is now cached locally in `$XDG_CACHE_HOME/mirrorman/arch_status.json` with `ETag` and `If-Modified-Since` conditional HTTP request headers (`304 Not Modified` support).
- **Offline Startup Resilience** — GUI and CLI gracefully fall back to cached status if offline or experiencing connection drops.
- **Fast Startup** — GUI populates country lists instantly without waiting for network responses.

### Performance
- **Worker-Pool Mirror Testing** — Replaced chunk-based batching in `test_all_speeds_concurrent` and `check_mirror_availability` with a concurrent work-stealing queue, preventing slow mirrors from stalling workers.
- **Connection Reuse** — Reused a shared `reqwest` client across speed tests instead of reallocating TLS contexts per thread.

### Fixed
- **CLI Sync & Backup Privileges** — Routed `mirrorman-cli sync` and `mirrorman-cli backup` through `SyncManager` and `HelperClient` so unprivileged users can execute them without permission errors.
- **CLI Output Formatting** — Fixed column header alignment in `mirrorman-cli` mirror tables.
- **Paccache Error Handling** — Provided helpful guidance when `pacman-contrib` is missing.

### Changed
- Bumped version to 0.5.3 across all crates, PKGBUILD, man page, and user agents.
- Modernized PKGBUILD with SPDX license identifier (`GPL-3.0-or-later`) and `optdepends`.

## [0.5.2] - 2026-08-21

### Security
- **SHA256 verification for BlackArch strap.sh** — replaced SHA1 hash check with SHA256 (`58ce783c...`), eliminating collision risk.
- **Mutex poisoning recovery** — all `.lock().unwrap()` calls replaced with `.lock().unwrap_or_else(|e| e.into_inner())` so the GUI stays responsive even after a panicked thread.
- **tempfile for fallback files** — hardcoded `/tmp/mirrorman_*` paths replaced with `tempfile::NamedTempFile` (auto-cleaned, race-condition safe).

### Added
- **Mirror search/filter** — new SearchEntry above the mirror list filters by URL, country, and protocol in real time.
- **Enable All / Disable All** — bulk toggle buttons in the mirror toolbar.
- **Sort by Reliability** — new dropdown option alongside Speed, Health, Country, Age.
- **Remove repository** — `RepoConfig::remove_repository()` strips a custom repo section from pacman.conf with proper rollback.
- **Configurable auto-refresh timer** — sidebar switch + interval selector (5 min / 15 min / 30 min / 1 h / 2 h / 6 h).
- **Toast notifications** — non-blocking `adw::Toast` feedback for copy, sync, save, and cache operations.
- **Keyboard shortcuts** — Ctrl+R (refresh), Ctrl+S (sync), Ctrl+F (focus search).
- **Window state persistence** — window geometry saved to `~/.config/mirrorman/window-state` and restored on launch.
- **CLI: `backup`** — timestamped mirrorlist backup via CLI.
- **CLI: `clean`** — `paccache` wrapper with `--keep` and `--dry-run`.
- **CLI: `sync`** — save mirrorlist + `pacman -Sy` in one step.
- **CLI: `diff`** — show diff between current and proposed mirrorlist.
- **CLI: `test-mirror <url>`** — speed-test a single mirror URL.
- **CLI: `export -o <path>`** — export mirrorlist to file or stdout.
- **CLI: `completions <shell>`** — generate shell completions (bash/zsh/fish).
- **Arch-aware speed test URL** — detects `aarch64`, `armv7h`, `i686`, `x86_64` instead of hardcoding x86_64.
- **Backup rotation** — keeps 10 most recent mirrorlist backups, prunes oldest automatically.
- **AppStream metainfo.xml** — proper Linux app store metadata with release notes.
- **Desktop keywords expanded** — added update, sync, cache, ranking.
- **Polkit action for cache clean** — `com.parchlinux.mirrorman.clean-cache` added to policy.

### Fixed
- `toggle_repo_text` panic when snippet is `None` and section already enabled.
- Stale `USER_AGENT` header still referencing 0.4.2.

### Changed
- Bumped to version 0.5.2 across all crates, PKGBUILD, man page, and about dialog.
- 58 unit tests passing (13 pacman_settings, 13 toggle/remove, 8 cli, 14 core, 8 integration, 2 helper).

## [0.5.1] - 2026-08-11

### Security
- **Helper hardening**: every `mirrorman-helper` method now requires a polkit check tied to the caller's actual process id (no more trusting the sender name alone); each operation maps to a dedicated polkit action (`edit-mirrorlist`, `edit-pacman-conf`, `sync-repos`, `third-party`).
- **Strict argument allow-lists** shared between client and service (`src/helper_guard.rs`): `pacman` is limited to `-S/-Sy/-Syy/-Su/-Syu/-Syyu/-Sc/-U` plus `--noconfirm/--needed/--refresh/--clean`; `--root`, `--config`, `--dbpath`, `-r` and similar escapes are rejected. `pacman-key` is limited to `--recv-key`/`--lsign-key` with a hex key id and optional `--keyserver`. `cp` is limited to mirrorlist backups under `/etc/pacman.d/`.
- **Removed arbitrary `bash -c` execution**: BlackArch bootstrap now runs through a dedicated `RunBlackArchStrap` D-Bus method that executes the single pinned, SHA1-verified `strap.sh` script. `bash` and `curl` are no longer reachable via `run_command`.
- **Client-side validation**: `HelperClient` validates every invocation with the same allow-lists before touching D-Bus or the `pkexec` fallback, so unprivileged code cannot inject arbitrary commands.
- **Bus policy tightened**: the system bus config now only allows method calls to the `com.parchlinux.mirrorman.Helper` interface and denies signals to the service name.

### Fixed
- Country filter selection now actually filters mirrors (FlowBox child wrappers were never downcast to the toggle widgets, so the selected-country set was always empty).
- Repository toggle worker threads no longer block the main thread; all poll-loop state is handled with explicit clones.

### Changed
- Version bumped to 0.5.1.

## [0.5.0-beta.1] - 2026-07-24

### Added
- **Mirror Health Dashboard**: Extended Arch API integration with score, completion percentage, and latency stddev metrics.
- **One-Click Best Setup**: Intelligent multi-country mirror auto-selection algorithm prioritizing high-reliability servers.
- **Privilege Separation Overhaul**: Replaced `pkexec` invocations with `mirrorman-helper` D-Bus system service (`com.parchlinux.mirrorman.Helper`) and systemd system unit (`mirrorman-helper.service`).
- **Adaptive Libadwaita Layout**:
  - `adw::OverlaySplitView` for responsive mobile screens (<600px width) with headerbar toggle button (`sidebar-show-symbolic`).
  - `adw::BottomSheet` embedded drawer for Pacman Settings with drag handle and auto-opening sheet transition.
- **Mirrorlist Diff Preview**: Interactive diff window (`show_diff_dialog`) comparing existing vs proposed mirrorlist before saving.
- **Template Profile Manager**: Save, load, list, and delete custom mirrorlist profiles stored in `~/.config/mirrorman/templates/*.json`.
- **Transaction History Log Viewer**: Integrated `/var/log/pacman.log` transaction viewer for package install, upgrade, and removal history.
- **Auto Refresh Timer**: Background systemd timer integration (`mirrorman-refresh.timer` / `mirrorman-refresh.service`) and standalone `mirrorman-cli` binary.
- **Automated Unit & Integration Test Suite**: 11 unit and integration tests covering mirror ranking, templates, log parsing, CLI, and D-Bus client security.

### Changed
- Refactored crate structure into a modular Rust library (`src/lib.rs`) sharing logic cleanly across binary targets.
- Replaced deprecated `adw::AboutWindow` with `adw::AboutDialog`.
- Updated Persian (`fa`) translation catalog with entries for all v0.5.0 features.

### Security
- Eliminated raw system shell invocation paths in favor of whitelisted D-Bus IPC methods.

## [0.4.2] - 2026-07-12

### Fixed
- Enable/disable mirror button freezing the application (deadlock on re-entrant mutex during UI rebuild)
- Mirrors that fail availability test are now disabled by default

## [0.4.1] - 2026-07-12

### Fixed
- Missing slash before `$repo` in generated mirrorlist causing all mirrors to return HTTP 404

## [0.4] - 2026-07-10

### Added
- SigLevel dropdown in Add Repository dialog (Never, Optional, Required, etc.)
- Mirrorlist backup with timestamp button (pkexec cp)
- Share/copy mirror configuration to clipboard (gtk4 clipboard)
- BlackArch strap.sh SHA1 verification on install
- ArchLinuxCN archlinuxcn-keyring auto-install
- SigLevel support in custom and third-party repository sections
- Backup and Share buttons in the toolbar

### Changed
- Bumped version to 0.4
- Persian translations: filter→صافی, file→پرونده, system→سامانه, copy→رونوشت, clipboard→بریده‌دان
- Translation .pot and .po files updated with all new strings (now 90+ entries)
- Iranian mirror count decreased from 5 to 3 (removed dead mirrors)
- Third-party repo toggles now use internal slugs instead of display names
- Sort/rank buttons enabled immediately after Iran Blackout adds mirrors
- Pacman.conf regex relaxed to detect sections with trailing content

### Fixed
- Third-party repo name mismatch breaking toggle (display name vs internal slug)
- Dead Iranian mirrors mirror.0-1.cloud and mirror.kernel.ir (connection failed)
- Multilib Include lines dropped on re-enable
- Chaotic-AUR/ArchLinuxCN detection failing due to over-strict regex anchor
- SigLevel missing from generated third-party repo sections
- Toggle switch state not reverting on config write failure

## [0.3] - 2026-07-10

### Added
- Full Rust rewrite of Python mirrorman GUI
- Package cache cleaning (pacman -Sc)
- Custom repository addition dialog with name and URL entry
- License and changelog.md from original Python project

### Changed
- Ported from Python/GTK4 to Rust/gtk4-rs/libadwaita
- Concurrent speed testing (50 worker threads)
- Persian translation updated with new UI strings
- Translation .pot and .po files updated with 15 new strings

## [0.2.1] - 2026-04-15

### Added
- Full Persian (Farsi) translation support
- Gettext localization system
- Roadmap document for future features

### Changed
- README completely rewritten with better formatting
- Application ID changed to com.parchlinux.mirrorman
- PKGBUILD now uses git source instead of tarball
- Improved Persian translations for pacman options
- Iran Blackout feature translated to "اینترنت داخلی"

### Fixed
- Duplicate "Country" entry in po file causing msgfmt failure
- Multiple untranslated UI strings now properly wrapped in _()

## [0.2] - 2026-03-15

### Added
- Iran Blackout button for quick access to common Iranian mirror URLs
- Concurrent mirror testing for faster ranking
- Repository toggles for Chaotic-AUR, BlackArch, and ArchLinuxCN
- Pacman settings configuration window
- About dialog with changelog

### Changed
- Updated UI to follow Libadwaita design guidelines
- Improved error handling and user feedback

### Fixed
- Mirror parsing issues
- Configuration file handling

## [0.1] - 2026-01-15

### Added
- Initial release
- Mirror fetching from Arch Linux mirror status API
- Mirror filtering by country, protocol, and IP version
- Mirror testing and speed ranking
- Repository management (core, extra, multilib)
- System update functionality
- Mirrorlist saving with pkexec privilege escalation

---

## Translation Status

| Language | Status | Coverage |
|----------|--------|----------|
| English | Complete | 100% |
| Persian (fa) | Complete | ~95% |

To contribute translations, edit the `.po` files in the `po/` directory and compile them with `msgfmt`.

## Installation from Source

```bash
# Clone the repository
git clone https://git.xerocloud.ir/sohrab/mirrorman.git
cd mirrorman

# Compile translations
msgfmt -o locale/fa/LC_MESSAGES/mirrorman.mo po/fa.po

# Run the application
python src/main.py

# Or build package
makepkg -sic
```

## Reporting Issues

Please report bugs and feature requests on the GitHub issues page or post on the Parch Linux Forum.