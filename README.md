# Avalon

**Pre-alpha · Active development · Windows x64**

Avalon is a native Rust and Win32 file manager with an optional taskbar and Start
menu preview. Its design starts with a simple question: **can you finish a task
without losing your place?**

Open a project on the left, browse to a release folder on the right and move a
file between them. Both paths stay visible while you work. We want the Start
menu, settings and desktop to use the same navigation model, so finding a setting feels as
familiar as finding a file.

![Avalon in Amber Phosphor with the Design folder open on the left and the Preview folder open on the right](docs/images/avalon-quick-nav.png)

*Quick Nav in a running preview with sample files. The highlights trace each
path from the first folder to the current column.*

[Download Pre-alpha 6](https://github.com/ColinGarySmith/Avalon/releases/tag/v0.1.0-pre-alpha.6) · [Changelog](CHANGELOG.md) · [Build and run](#build-and-run-alongside-windows-explorer) · [Try Quick Nav](#try-quick-nav) · [Test results](#test-results) · [Give feedback](#give-feedback)

> [!WARNING]
> **Keep Windows Explorer running as your shell.** Development is continuous
> and file operations can change between builds. Test moves, overwrites, delete
> and undo with disposable files. Keep backups of anything important.

## How Avalon is built

Avalon is an AI-driven project with **OpenAI Codex** as the coding agent.
A **senior QA engineer leads the design and testing**, sets the interaction
rules, and evaluates the preview on a daily desktop and in a Windows 10 VM.
Codex uses that feedback to implement changes, write and run regression checks,
and prepare builds for the next QA pass.

The goal is a fast, quiet shell that helps you keep your place. The QA process
checks ordinary workflows end to end, including whether a copy finishing in
another pane, launching a shortcut, or switching tabs interrupts what you’re
doing. Performance claims require like-for-like tests with the same workload
and a clear account of which Windows components each build relies on.

## What changed from WinRust?

Avalon forked from [WinRust at `e69e9de`](https://github.com/ColinGarySmith/Avalon/commit/e69e9de91dd1bdd009ec8e0baf4acd7b0e2feb94).
It keeps WinRust’s Git history, Rust workspace, Win32 controls and much of its
file manager. The build still produces
`rust-explorer.exe` and `topbar.exe` under their original Cargo package names.
Avalon’s long-term goal is a complete Windows shell replacement. Today the
standalone previews are the easiest way to try the work in progress.

Our design priorities are predictable controls, quick keyboard access and
a quiet desktop. We want people to control what appears on screen, down to
the shortcuts, colours and spacing. Ads, upsells and unsolicited recommendations
have no place in that design.

| Area | What you can try in Avalon |
| --- | --- |
| [Quick Nav](plugins/rust-explorer/src/menus/quicknav) | Open folders in cascading columns with one click. Scroll each long column independently, resize columns, browse archives or enable delayed hover. Use the Play button to launch shortcuts and executables while keeping their actions visible. |
| [Dual panes](plugins/rust-explorer/src/panes.rs) | Keep independent tabs and paths on each side. Drag between columns and watch the receiving folder refresh in place. |
| [Recycle Bin](plugins/rust-explorer/src/recycle) | Open it in either pane in Details view. The Bin remembers its column widths and sort order separately, and each tab keeps its Bin filter and selection. With full-row selection off, unused row space behaves like the background. |
| [File operations](plugins/rust-explorer/src/jobs/journal.rs) | Follow progress in the window, resolve merge conflicts in the receiving pane and undo a supported batch with Ctrl+Z. The full Quick Nav context menu includes a confirmed **Delete permanently** action that bypasses the Recycle Bin. |
| [Appearance](common/src/style/phosphor.rs) | Use compact rows, square corners and opaque surfaces. Click the theme name in the status bar to try Amber Phosphor, Green Phosphor or Ice Blue and adjust the icon tint. |
| [Taskbar and Start](plugins/topbar/src/shell_preview.rs) | The flat preview follows Avalon’s theme and shows running windows and individual Avalon tabs on their monitor. Click a tab button to switch to its saved view, or click the folder button to open a fresh Avalon window. Right-click the bar to open the classic Start menu or switch between top and bottom docking. |

The [Avalon design brief](docs/fork-design.md) covers the longer-term plan,
previous test results and the Windows components Avalon still calls.

## Download and try the preview

The published ZIP is **Pre-alpha 6**. The feature list above describes the current source on `main`. Build from source to try the newer changes.

Download the [Windows x64 ZIP](https://github.com/ColinGarySmith/Avalon/releases/tag/v0.1.0-pre-alpha.6), extract it and open **Avalon Explorer.exe**. To try the taskbar and Start menu, open **Avalon Taskbar Preview.exe**. Right-click an empty part of the bar and choose **Close preview** when you're done. Leave Windows Explorer running as your shell. The ZIP includes launch instructions, license notices and a separate download checksum on the release page.

## Build and run alongside Windows Explorer

Use a normal PowerShell window on **64-bit Windows**. Install Git, current
stable Rust with the MSVC toolchain (`x86_64-pc-windows-msvc`) and Visual Studio
Build Tools with **Desktop development with C++** and a Windows SDK. You need
a copy of this public repository. The first build needs network access to fetch any dependencies missing from Cargo’s cache.

### 1. Build the standalone previews

```powershell
git clone https://github.com/ColinGarySmith/Avalon.git
cd Avalon
cargo build --locked --release -p rust-explorer -p topbar --features rust-explorer/shell-preview,topbar/shell-preview
```

If you already have a checkout, run the Cargo command from the folder containing
the root `Cargo.toml`. Add `--offline` once the dependencies are cached.

### 2. Compare the same folder in both windows

Press **Win+E** and open Downloads in Windows Explorer. Start Avalon on the
same folder, substituting another path if you’ve moved Downloads.

```powershell
.\target\release\rust-explorer.exe --new-window --quick-nav "$env:USERPROFILE\Downloads"
```

This opens an ordinary window. Close it to finish. To browse an SMB share,
replace the folder argument with a quoted UNC path such as `'\\server\share\Projects'`.

### 3. Try the taskbar, tabs and Start

```powershell
.\target\release\topbar.exe --shell-preview
```

Open two folders in separate Avalon tabs, then click their buttons in the
taskbar preview. Each button activates its exact tab and restores the saved
view. Running buttons use solid rectangular shades, with a stronger shade for
the active window or tab. Choose a different theme from Avalon’s status bar
to see the taskbar update live.

Right-click an empty area of the preview bar and choose **Close preview** to exit.
Always use the preview flag. The ordinary WinRust taskbar build can hide the
Windows taskbar. Leave the inherited installer, shell registration and
`--desktop` mode out of this side-by-side test.

The build puts both executables in `target\release`. If you already have
the separate **Avalon-Latest** folder, see the [local publisher guide](AVALON.md).
Avalon still uses some WinRust settings paths, including
`%APPDATA%\WinRust\explorer-view.txt`.

## Try Quick Nav

**Start** at the top of Quick Access opens your Windows Start Menu folder. Use its cascading columns to browse your shortcuts.

1. **Follow a trail.** Click a folder once, then a subfolder in the next column. Choose a sibling in an earlier column. The columns to its right should follow the new choice.
2. **Check file details.** Double-click a folder to see Date modified, Type and Size. Press **Alt+Left** to go back. The previous Quick Nav trail and highlights should return.
3. **Work in two places.** Press **Ctrl+Shift+D** to split the window. Browse independently on the right. Toggle the split again to keep the active pane.
4. **Scroll one column.** Open a folder with enough items to show a scrollbar, then open a subfolder. Drag the first column’s scrollbar and check that the neighboring column keeps its place.
5. **Launch a shortcut.** Click its name to see the action column, or click its **Play** button to launch it directly. Return to Avalon and check that the trail is still open.
6. **Check numeric sorting.** Create folders named `Season 1`, `Season 10` and `Season 2`. With Name ascending, both Quick Nav and Details should show **1, 2, 10**.

### Example: merge a folder and undo it

Make these sample folders on the same local drive. Put different text in the
two `notes.txt` files so you can tell the originals apart.

```text
Left                          Right
Source\                       Destination\
  Bundle\                       Bundle\
    notes.txt                     notes.txt
    Drafts\                       keep.txt
      outline.txt
```

Start each pane one level above the example folders. Click **Source** on the
left. On the right, click **Destination**, then **Bundle**. Drag **Bundle**
from the left onto the highlighted **Destination** row on the right.
Dropping onto the right-hand **Bundle** row would create another level of nesting.

Choose **Merge**. When Avalon asks about `notes.txt`, try one choice per run.

| Choice | What to check |
| --- | --- |
| Skip | The incoming `notes.txt` stays in Source. Drafts moves across. |
| Keep both | The destination keeps its original and gains the incoming file under a new name. |
| Replace | The destination’s `notes.txt` now has the incoming contents. |
| Cancel | Both trees remain intact if you cancel at the conflict prompt. |

After Skip, Keep both or Replace, press **Ctrl+Z once in the receiving pane**.
Check that both original files have their starting contents, Drafts is back
on the left and `keep.txt` is untouched. Both panes should still show the same
highlighted paths. A plain drag between different drives or SMB shares normally
**copies** the files, leaving the source in place.

## Test results

**880 passed, 0 failed, and 14 opt-in tests skipped** for the current Windows x64 preview build from `main`. The published Pre-alpha 6 build passed 877 tests.
These counts cover the two preview packages with `shell-preview` enabled.
The other WinRust workspace packages have separate tests.

| Suite | Passed | Failed | Ignored |
| --- | ---: | ---: | ---: |
| File manager | 337 | 0 | 4 |
| Taskbar and Start | 516 | 0 | 10 |
| Taskbar integration tests (8 layout + 19 Start pins) | 27 | 0 | 0 |
| **Total** | **880** | **0** | **14** |

Run this from the repository root to get the counts for your checkout.
Ignored tests include benchmarks and checks that need local fixtures,
hardware or a particular Windows shell configuration.

```powershell
cargo test --locked -p rust-explorer -p topbar --features rust-explorer/shell-preview,topbar/shell-preview -- --test-threads=1
```

### Recent desktop checks alongside Windows Explorer

- On the Windows 10 Hyper-V VM, Quick Nav browsed the guest account’s Start folder, Back stepped through its cascade, and the File Explorer and Control Panel shortcuts opened while the native Start menu remained available.
- In the local preview, Quick Nav scrollbars moved independently. Play launched a shortcut from the first and nested columns. The taskbar followed a live theme change, restored a minimized Avalon window on the correct tab and reopened a parked split pane on the selected tab.
- Cancel left the disposable permanent-delete fixture intact. Confirm removed the intended file or folder. When a test folder contained a junction, the junction’s target remained intact.

### Earlier pre-alpha checks alongside Windows Explorer

- **Start and launch.** The Open Avalon shortcut launched the local preview. The packaged taskbar's This PC command opened Avalon. Both Start menus read the same per-user Start Menu folder. Back stepped through a nested Apps branch before leaving Start.
- **Quick Nav.** The icon next to Refresh opened Details for the current folder and restored its columns on the second click. The first divider resized independently and remembered its width. The return trip passed across tabs and both split panes.
- **File workflows.** The first-use QA pass verified SMB-to-C: copy and local deletion, merge and undo, ZIP and 7z Unicode extraction, and browsing and scrolling WinSxS with 14,739 entries. Grouped Small icons in Downloads stayed intact during the hover test.

The earlier taskbar Start menu and Avalon’s Quick Access Start entry both browsed the per-user Windows Start Menu folder. The current taskbar’s folder button opens Avalon, and the classic menu is still available from the bar’s context menu.

### Recycle Bin and dual-pane regression test

The [split-pane test](scripts/Test-AvalonRecycleBinSplit.ps1) drives Avalon with Recycle Bin on either side and a regular folder in Details on the other. It checks independent sorting and column widths, both splitter directions, Refresh, Back and Forward, maximize and restore, collapse to either active pane, and persistence across restart. It uses an isolated settings profile and leaves the Recycle Bin contents in place. Run it from the repository root on an interactive desktop at 100% scaling with the mouse and keyboard free.

```powershell
foreach ($side in 'Right', 'Left') {
    powershell -NoProfile -STA -ExecutionPolicy Bypass -File .\scripts\Test-AvalonRecycleBinSplit.ps1 -BinSide $side
    if ($LASTEXITCODE) { throw "Recycle Bin split test failed for $side" }
}
```

### Interactive merge and undo test

The [merge and undo script](scripts/Test-AvalonMergeUndo.ps1) drives a real
Avalon window. Use an interactive desktop at 100% scaling. Leave the mouse
and keyboard free during the run. It creates disposable folders under
`target` and compares both folder trees, SHA-256 hashes and Quick Nav
screenshots before the move and after undo.

After building, review the script before running it. The loop starts a fresh
PowerShell process for each choice. If your local policy already permits scripts,
you can omit `-ExecutionPolicy Bypass`. This option applies only to the test process.

```powershell
foreach ($choice in 'Skip', 'KeepBoth', 'Replace') {
    powershell -NoProfile -STA -ExecutionPolicy Bypass -File .\scripts\Test-AvalonMergeUndo.ps1 `
        -Decision $choice -Preview .\target\release\rust-explorer.exe
    if ($LASTEXITCODE) { throw "Merge and undo failed for $choice" }
}
```

Skip, Keep both and Replace each passed the move and undo checks on the
release preview at `d21e55d`. These interactive checks run separately from the
Cargo tests.

For a network test, copy a disposable file between writable shares, compare both files with
`Get-FileHash` and check that the new file appears without reopening the folder.

## What still needs testing?

Our targets are Windows 10 IoT Enterprise LTSC and Windows Server 2022 and 2025
with Desktop Experience. We still need broader testing on Server,
over RDP and across monitors with different DPI settings. Windows handles
some context commands, virtual folders, credentials and elevation. Testing
with `explorer.exe` stopped belongs in a disposable VM. Left and right
taskbar docking, auto-hide, broader virtual-desktop coverage and the themed
notification area are part of the design brief.

## Give feedback

**Feedback from everyday use is the priority during pre-alpha.** If Avalon
interrupts you, loses your place or needs an extra click, [open an issue](https://github.com/ColinGarySmith/Avalon/issues/new).
Include the commit (`git rev-parse --short HEAD`), Windows build, display
scaling, steps, expected result and what happened. For transfers, include
local or SMB, drag direction, modifier keys and which pane had focus. Use
sample paths and filenames to keep personal information out of reports.

## Credits and licensing

Thanks to the WinRust authors and contributors. The [original README](https://github.com/ColinGarySmith/Avalon/blob/e69e9de91dd1bdd009ec8e0baf4acd7b0e2feb94/README.md)
and [commit history](https://github.com/ColinGarySmith/Avalon/commits/main/) preserve the upstream work.
Some inherited documentation and build workflows still describe the WinRust installer.

Avalon is available under [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE).
