# Avalon local workspace

Work on Avalon in this repository on `main`. The first Avalon snapshot is
`193c9f0`, directly descended from WinRust `e69e9de`. Compare with
`git diff e69e9de HEAD` to see the changes. The branch tracks
`origin/main` on GitHub. The three upstream side branches are archived under
`winrust/`. For a fresh checkout, follow the [standalone build instructions](README.md#build-and-run-alongside-windows-explorer).

If you already use the local preview bundle, keep Avalon-Latest beside this checkout.
Open Avalon.lnk and Quick Nav.lnk
start the standalone file manager alongside Explorer. The taskbar preview
is a separate program. No installation is required.

## Publish a tested preview

Close the preview windows before publishing. Run from the Avalon root.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\Publish-Avalon.ps1
```

The publisher uses the locked offline Rust workspace and shell-preview
features. It tests both packages before building their release executables.
It replaces changed preview binaries only. The matching copy lives in
Avalon-Latest\Tools\Publish.ps1. If you edit the publisher, keep both copies
in sync. Launch shortcuts, local settings and build outputs live outside Git.

## Interactive merge and undo test

Use a dedicated Windows desktop at 100% scaling. This test controls the
mouse and keyboard. It runs the published preview against disposable local
folders under target. Each run saves screenshots there. Run each decision
in a fresh process.

```powershell
foreach ($decision in 'Skip','KeepBoth','Replace') {
    powershell -NoProfile -STA -ExecutionPolicy Bypass -File .\scripts\Test-AvalonMergeUndo.ps1 -Decision $decision
    if ($LASTEXITCODE) { throw "Failed $decision" }
}
```

The test checks the move, sends Ctrl+Z to the receiving pane, then compares
folder paths, file hashes and Quick Nav screenshots with the original state.
