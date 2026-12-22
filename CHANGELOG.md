# Changelog

## 3.5.5 - Full-Screen Settings & 5-Target Releases

- **Full-Screen Settings**: Settings now opens as a dedicated two-pane full-screen view with grouped navigation and a draggable divider, replacing the previous Settings dialog.
- **Simplified Workspace & Sidebar**: Grouped sidebar navigation, a cleaner module workspace, and a redesigned Keyboard Shortcuts category keep configuration in one place.
- **Five Release Targets**: Releases now build for Windows x64 and arm64, Linux x64 and arm64 (AppImage, `.deb`, `.rpm`, and standalone CLI), and macOS Apple Silicon, with a single complete update manifest.
- **Expanded Headless CLI**: Removed the MCP server and added OpenSubtitles plus standalone media utilities to `syncforge-cli` (`opensubtitles`, `extract`, `convert-opus`, `sync-sub`, `match`).
- **Custom Track Merge**: Source B now supports subtitle files up to depth 1, alongside targeted drag-and-drop and a batch metadata editor.
- **Docs & Frontend**: Added OS-specific development setup instructions to the README, modernized the frontend per Modern Web Guidance, and refreshed web, Cargo, and MCP dependencies.
