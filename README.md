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

[Build and run](#build-and-run-alongside-windows-explorer) · [Try Quick Nav](#try-quick-nav) · [Test results](#test-results) · [Give feedback](#give-feedback)

> [!WARNING]
> **Keep Windows Explorer running as your shell.** Development is continuous
> and file operations can change between builds. Test moves, overwrites, delete
> and undo with disposable files. Keep backups of anything important.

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
| [Quick Nav](plugins/rust-explorer/src/menus/quicknav) | Open folders in cascading columns with one click. Type the start of a name, resize columns, browse ZIP files or enable delayed hover under View. |
| [Dual panes](plugins/rust-explorer/src/panes.rs) | Keep independent tabs and paths on each side. Drag between columns and watch the receiving folder refresh in place. |
| [File operations](plugins/rust-explorer/src/jobs/journal.rs) | Follow progress in the window, resolve merge conflicts in the receiving pane and undo a supported batch with Ctrl+Z. |
| [Appearance](common/src/style/phosphor.rs) | Use compact rows, square corners and opaque surfaces. Click the theme name in the status bar to try Amber Phosphor, Green Phosphor or Ice Blue and adjust the icon tint. |
| [Taskbar and Start](plugins/topbar/src/shell_preview.rs) | Try a cascading Start menu, per-monitor window buttons and top or bottom placement in a separate preview. |

The [Avalon design brief](docs/fork-design.md) covers the longer-term plan,
previous test results and the Windows components Avalon still calls.

## Build and run alongside Windows Explorer

Use a normal PowerShell window on **64-bit Windows**. Install Git, current
stable Rust with the MSVC toolchain (`x86_64-pc-windows-msvc`) and Visual Studio
Build Tools with **Desktop development with C++** and a Windows SDK. You need
read access to this GitHub repository. The first build needs network access to fetch any dependencies missing from Cargo’s cache.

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

### 3. Optionally try the taskbar and Start menu

```powershell
.\target\release\topbar.exe --shell-preview
```

Right-click an empty area of the preview bar and choose **Close preview** to exit.
Always use the preview flag. The ordinary WinRust taskbar build can hide the
Windows taskbar. Leave the inherited installer, shell registration and
`--desktop` mode out of this side-by-side test.

The build puts both executables in `target\release`. If you already have
the separate **Avalon-Latest** folder, see the [local publisher guide](AVALON.md).
Avalon still uses some WinRust settings paths, including
`%APPDATA%\WinRust\explorer-view.txt`.

## Try Quick Nav

1. **Follow a trail.** Click a folder once, then a subfolder in the next column. Choose a sibling in an earlier column. The columns to its right should follow the new choice.
2. **Check file details.** Double-click a folder to see Date modified, Type and Size. Press **Alt+Left** to go back. The previous Quick Nav trail and highlights should return.
3. **Work in two places.** Press **Ctrl+Shift+D** to split the window. Browse independently on the right. Toggle the split again to keep the active pane.
4. **Check numeric sorting.** Create folders named `Season 1`, `Season 10` and `Season 2`. With Name ascending, both Quick Nav and Details should show **1, 2, 10**.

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

**876 passed, 0 failed, 14 ignored** on Windows x64 at [`d21e55d`](https://github.com/ColinGarySmith/Avalon/commit/d21e55d7ec3de6ad78753b84e62df0aea0b702f7).
These counts cover the two preview packages with `shell-preview` enabled.
The other WinRust workspace packages have separate tests.

| Suite | Passed | Failed | Ignored |
| --- | ---: | ---: | ---: |
| File manager | 333 | 0 | 4 |
| Taskbar and Start | 516 | 0 | 10 |
| Taskbar integration tests (8 layout + 19 Start pins) | 27 | 0 | 0 |
| **Total** | **876** | **0** | **14** |

Run this from the repository root to get the counts for your checkout.
Ignored tests include benchmarks and checks that need local fixtures,
hardware or a particular Windows shell configuration.

```powershell
cargo test --locked -p rust-explorer -p topbar --features rust-explorer/shell-preview,topbar/shell-preview -- --test-threads=1
```

### Interactive Windows test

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
with `explorer.exe` stopped belongs in a disposable VM.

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
