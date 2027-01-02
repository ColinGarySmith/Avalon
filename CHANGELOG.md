# Avalon changelog

## Unreleased

### Explorer

- Open the full context menu directly from Quick Nav for files, folders and drives, and for This PC.
- Added a confirmed permanent delete command and reduced redundant metadata reads during background deletion.
- Added themed scrollbars to overflowing Quick Nav columns.
- Added direct-launch Play buttons for executables and shortcuts.

### Taskbar preview

- The themed folder button opens a fresh Avalon window. The bar’s context menu still offers the classic Start menu.
- The flat, borderless surface follows Avalon’s theme, and the folder icon is larger in both icon sizes.
- Each Avalon tab has its own taskbar button. Clicking it brings the owning window forward and restores the saved tab view.
- Running tasks use full rectangular button highlights in place of underlines.

### Maintenance

- Shared drawing and context-menu code, removed unused Task Manager stubs and removed an obsolete module-size exemption.
- Simplified Run command discovery and made its test independent of installed apps.
- Documented the Codex-driven development workflow and senior QA leadership.

## v0.1.0-pre-alpha.6

### Fixed

- Right-click opens the item menu for files and folders in Quick Nav, including nested columns.
- Dismissing the menu preserves the open cascade. Copy and Rename use the clicked item.

### Verified

- Checked right-click at the root and in nested columns on Windows 10 alongside Explorer. Escape preserved the trail and Copy picked up the exact nested file.
- The default preview suite passed 877 tests. The 14 opt-in tests were excluded.

## v0.1.0-pre-alpha.5

### Fixed

- Refresh and tab switching restore the open Quick Nav columns.
- Address editing and folder search use the deepest folder visible in Quick Nav. Back from the search restores the trail.
- The Quick Nav icon stays beside Refresh in both panes and is disabled in Recycle Bin.

### Verified

- All four navigation fixes passed in single-pane and split-pane tests alongside Windows Explorer. Recycle Bin's disabled button stayed in place at wide and narrow split widths.
- The default preview suite passed 877 tests. The 14 opt-in tests were excluded.

## v0.1.0-pre-alpha.4

- Restored the Avalon-Latest launcher and fixed Start's This PC handoff in the ZIP.
- Unified Start's shortcut source and made Back step through the Start cascade.
- Added the Quick Nav Details toggle and adjustable first column.
- Fixed grouped Small icons repaint corruption and updated the merge-and-undo test for compressed columns.

## v0.1.0-pre-alpha.3

- Embedded Recycle Bin in Explorer, with Details-only layout, separate widths and sorting, and per-tab filter and selection.
- Added Start to Quick Access and verified Recycle Bin in either split pane.
- Fixed a debug ZIP compression counter underflow and stabilized the snap-preview test fixtures.

## v0.1.0-pre-alpha.2

- Fixed snap-preview stacking and made ZIP interoperability tests work under Restricted PowerShell policy.

## v0.1.0-pre-alpha.1

- Published the initial standalone Explorer and taskbar previews.
