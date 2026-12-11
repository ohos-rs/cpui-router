# Changelog

All notable changes to `cpui-router` are documented in this file.

## [0.2.0] - 2026-12-11

### Changed

- **Breaking:** Upgraded `cpui` dependency from `0.1.2` to `0.2.0` (compatible with `0.2.x`).
- Updated `Link::icon`, `Link::icon_end`, `NavLink::icon`, and `NavLink::icon_end` to accept `impl Into<cpui::IconSource>`, aligning with `cpui 0.2.0` so both `IconName` and `&Bitmap` icons work seamlessly.

### Added

- Added `Navigator::handle_system_nav` to wire CPUI's `Ui::back_pressed()` and `Ui::forward_pressed()` mouse/keyboard navigation inputs directly to router history (`back()` / `forward()`), demonstrated in `examples/basic.rs`.

## [0.1.0] - 2026-12-01

### Added

- Initial release of `cpui-router` with declarative `Routes`, `Route`, `Outlet`, `Layout`, `Link`, `NavLink`, `Redirect`/`Navigate`, bounded history, `use_*` hooks, and `use_blocker` navigation guards.
