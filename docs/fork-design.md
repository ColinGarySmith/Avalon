# Avalon project reference

Avalon is the project name for this WinRust fork. Keep the existing executable names and settings paths compatible with earlier previews.

This is the single reference for Avalon’s design, Explorer behaviour, outstanding work and test evidence. The first part sets requirements. The preview record describes particular builds. Check the current source and repeat the relevant test before treating an observation as current.

- [Shell design and requirements](#core-principle--keep-the-interface-consistent-and-reduce-context-switching) includes [Quick Nav](#quick-nav), platform targets and Windows dependencies.
- [Preview behaviour](#preview-behaviour) covers controls, preferences, Properties, transfers and recovery.
- [Usability and regression checks](#usability-and-regression-checks) pairs original findings with later verification.
- [Performance and compatibility evidence](#performance-and-compatibility-evidence) records the workloads, measurements and limits of earlier tests.

### Working from this brief with a local LLM

Give the model one reproducible task at a time. Include the relevant section, target build, expected behaviour and a disposable test fixture. Have it read the [repository instructions](../AGENTS.md) and the [Explorer instructions](../plugins/rust-explorer/AGENTS.md) before editing. Verify source paths against the checkout. Keep existing work intact and run previews alongside Explorer. Permanent shell changes require explicit approval.

Ask for the changed files, exact verification steps, observed results, remaining Windows dependencies and anything untested. Keep proposed behaviour separate from observed results. When a finding changes, update its status here and retain the original reproduction steps.

## Core principle — Keep the interface consistent and reduce context switching

Design the whole shell so users can follow a thought without losing their place. Make it easy to set a task aside and resume it, especially for people with ADHD who find switching contexts costly.

Keep familiar controls in predictable places across the shell. Let users inspect related information or handle a side task alongside their current work. When they return, show where they were and what they had selected so they can pick up where they left off.

Review every new workflow against two questions. Can someone who knows another part of the shell predict how this works? Can they finish a side task and return without retracing their steps?

## Target platforms

- Windows 10 IoT Enterprise LTSC
- Windows Server 2022 Desktop Experience
- Windows Server 2025 Desktop Experience

Validate each platform independently, including a Server RDP session. Host tests on Windows 10 are separate from compatibility testing on these targets.

## Shell behavior

Avalon aims to replace Explorer completely. Every shell operation must work with explorer.exe stopped. Avalon owns conflict resolution, progress, cancellation, recovery and errors in the originating view or destination pane. Keep focus, selection and navigation intact. Treat any Explorer prompt as a defect. Use Windows security UI for system-required consent and credentials. Test preview builds alongside Explorer until permanent replacement is explicitly approved.

Apply these rules across the entire shell, including Start, the taskbar, the desktop, the file manager, settings, and dialogs.

- Keep the shell free of ads, recommendations, upsells, and unsolicited prompts. If Windows or a third-party component forces one to appear, document where it appears and why the shell cannot suppress it.
- Interrupt the user only when an operation needs a decision or cannot proceed. State what happened and offer a clear next action. Keep routine progress and success feedback unobtrusive.
- Give every operation a short, consistent flow. Use the same labels, icons, shortcuts, and command positions for the same actions wherever they appear. If a command applies to the current view but needs a selection, keep it in place and visibly disabled until the selection is valid.
- Make common tasks understandable without a tutorial. Use familiar controls and plain language so users can tell what an action will do before choosing it and see the result afterward.

### Shell independence and Windows dependencies

Bring as much of the everyday desktop experience into Avalon as practical. Prioritise handoffs that interrupt common tasks, lose the user's place or fail when explorer.exe is stopped. Start with browsing, file operations, context commands, search, Properties and settings. Keep the route, selection and focus intact when an external component is necessary. Respect Windows consent, credentials and access controls.

Publish a dependency table with each preview. For each workflow, record what Avalon handles, which Windows APIs, services, shell components or third-party extensions it calls, who displays any UI, and what happens when Explorer is stopped. Distinguish ordinary platform APIs from dependencies on a running Explorer process. Document missing features, fallback behaviour, and any changes to services or settings, including how to reverse them.

Verify independence in a disposable VM with Explorer stopped. Check shell extensions, COM integration, virtual folders, accessibility, native shortcuts, application compatibility and recovery to Explorer. Record pass, partial, failed or untested for each platform and session type. Use these results to prioritise the next replacements.

## Protect the user's place

- Background work must never steal focus. A copy finishing or a slow share loading must leave keyboard input in the control the user is working in.
- Back restores the working view. Keep history, selection, scroll position, sort order, and search independent for each pane and tab.
- When switching from two panes to one, expand the active pane in place. Keep its tabs and working view intact, whichever side it occupied.

## File transfers

Keep ordinary background copies in the initiating Explorer pane. Show progress in the tab strip without activating it. Let the user inspect, pause, resume or cancel a transfer and return to the same working view. Completion must leave unrelated tabs, searches and panes alone.

## One continuous desktop, Start menu and Explorer

The desktop is the root of a browsable hierarchy. The taskbar’s themed folder button opens a fresh Avalon window. The **Start** location inside Avalon browses applications and shortcuts with Quick Nav. A folder window can begin anywhere along a path. Moving between Start and a full browser view should preserve the branch, selection, scroll positions and keyboard focus.

Give every shell object a place in this hierarchy, including individual settings, applications, tasks and processes. A location can gather related objects even when Windows stores them in different places. A pin is another route to the same object. Preserve the route the user took. For example, opening Mouse from a Start pin keeps that pin highlighted. Offer **Show in place** on search results to reveal the item in its usual location alongside its neighbours.

### Shared folder view

Treat each collection as a location users can browse, search, and return to. Reuse the same folder view for files, applications, settings, tasks, and processes. Keep tabs, navigation, the address bar, search, selection, and keyboard controls consistent. Back returns to the previous location, Enter opens the selected item, and Ctrl+F searches the current location by default.

Keep navigation controls in fixed positions. Adapt the columns and commands to the location and selection. Omit commands that have no meaning there. Name consequential actions explicitly so users can predict the result.

| Location | Each row represents | Commands |
|---|---|---|
| Folder | File or folder | Open, Copy, Rename |
| Recycle Bin | Deleted item | Restore, Delete permanently, Empty Recycle Bin |
| Applications | Installed application | Open, Pin, Uninstall |
| Running apps | Open window | Switch to, Close, Go to process |
| Processes | Running process with live resource usage | Inspect, End process |
| Settings > Display | Display or setting | Inspect, Change |

Keep pins and their order in sync across Start, the desktop and Explorer. Launching an application directly from Start remains a single action.

### Quick Nav

Offer Quick Nav as an optional browsing mode throughout the shell. It takes the cascading menus of Classic Shell and Open-Shell and keeps each level visible as a column. The highlighted choices form a readable trail from the origin to the current task.

- **Start with one column.** Show the contents of the starting location as a compact list of small icons and names. Omit detail columns. Use the same row height, spacing, typography, colours and focus cues for objects and commands.
- **Click once to move forward.** Selecting a folder or collection shows its contents immediately to the right. Repeat at every depth. Preserve the scroll position and highlight of the chosen item in every earlier column. Give the active column a distinct focus cue.
- **Act in place.** Folders show a chevron to indicate another level. Selecting a file by name shows its applicable context commands in the next column. Executables and shortcuts also show a filled Play button. Clicking Play launches the item and keeps its actions visible. A setting can show its control in that same space. Hovering must never run a command, launch an application or change a setting.
- **Change direction without starting over.** Choosing a sibling in any earlier column replaces only the columns to its right. Stepping back returns focus to the highlighted parent. A delayed response from an earlier selection must never replace the user's current branch.
- **Make hover-to-open optional.** Provide an adjustable delay. Keep the branch open while the pointer travels diagonally towards its child column, even if it crosses another row. A deliberate click takes precedence over pending hover actions.
- **Support the keyboard throughout.** Up and Down move between rows. Right enters the next column. Left returns to the highlighted parent. Enter opens the selected object or invokes the focused command. Escape dismisses the current action column and restores focus to its source.

### Fitting the trail to the window

The user controls the width of the entire window. Keep it fixed as the trail grows. Start with a preferred column width of about 30–50 mm, scaled for the current monitor. Let users adjust that width and the minimum width of earlier columns.

When the columns no longer fit, keep the current column at its preferred width where possible and **narrow all earlier columns together**. Keep each choice highlighted and individually accessible. Expand earlier columns again when the user steps back or widens the window. Once earlier columns reach their minimum width, allow horizontal scrolling through the trail and bring the active column into view. Preserve each column's vertical scroll position throughout.

### Design checks

- Follow **Desktop → Settings → Mouse → Pointer speed** and adjust the slider in the final column. The highlighted route stays visible while the user works.
- Follow **Desktop → Home → Documents → Notes.txt** and choose a file action in the same space. Return to Home and choose a different branch without reopening Start or losing the Home scroll position.
- Start from a pinned location, expand into Explorer, then navigate deeper than the window can fit. Check that earlier columns compress, the active choice remains readable and stepping back restores the available space.
- Repeat with keyboard navigation and with hover enabled. Cross several rows diagonally and verify that the intended branch stays open.

## Visual design

Use Windows 2000 and XP as references for information density. Use restrained dark colors, square corners, thin borders, flat opaque surfaces, compact menus and taskbars, and small, consistent icons. Ship the preview with Segoe UI. Provide configurable colors and font sizes. Keep all controls accessible by keyboard. Exclude animations, blur, acrylic, gradients, transparency, advertising, recommendations, widgets, and news.

## Architecture and builds

Use native Rust and Win32. Keep Electron, WebView2, and .NET out of the dependency chain. Prefer event-driven updates and avoid unnecessary polling and background services. Keep configuration in local, human-readable files. Exclude telemetry, automatic updates, scheduled tasks, and unsolicited outbound connections.

Use compile-time feature selection for the two build profiles. **Desktop** includes full desktop functionality and multi-monitor support. **Server** favors a minimal, RDP-friendly build with indexing excluded.

## Desktop and file manager

### Taskbar and notification area

- Follow standard Windows taskbar behaviour for running apps, including switching to, restoring and minimising their windows. Retain ungrouped buttons and optional text labels.
- Give every open Avalon tab a taskbar entry, including additional tabs in the same Avalon window. Selecting an entry brings its owning window forward and activates the exact tab, preserving its navigation state. Update entries when tabs open, close, move between windows or change location.
- Keep a taskbar available on every virtual desktop and each configured monitor. Show tasks for the active desktop and the monitor they belong to. Allow each monitor’s bar to dock at the top, bottom, left or right, with independent DPI scaling. Provide small and large icons and Windows-style auto-hide that reveals the bar from its docked edge.
- Place the notification area at the conventional trailing end of the bar. Tint displayed icons towards the current Avalon palette while keeping them recognisable and preserving status marks. Keep Windows-style click, double-click, right-click, keyboard, tooltip and overflow behaviour. Let each application handle its own menu and actions.

For verification, switch between virtual desktops with different windows open. Move an Avalon tab between windows on different monitors and check that its taskbar entry activates it directly. Test all four edges, both icon sizes and auto-hide on mixed-DPI monitors. Compare tray interactions against Explorer with the same apps, including overflow icons and an app whose icon changes to show status.

### File manager

- Preserve native Windows keyboard shortcuts and application compatibility.
- Default the file manager to compact Details view. Show full paths and file extensions. Support tabs and an optional dual pane.
- Support native SMB and UNC paths, shell extensions, and shell context menus. Search indexing is opt-in on Desktop.

## Development and verification

Develop and test as standalone applications alongside Explorer. Preserve existing work and document changes. Exiting a preview should return the desktop to its prior state. Validate recovery to Explorer before offering any replacement mode. Obtain explicit approval before enabling permanent shell replacement.

Measure startup from process launch to a usable window. Record idle CPU, memory, and wakeups after startup settles, with the OS build, build profile, session type, display layout, and test duration. Check normal and RDP sessions with the same workload where practical. Use these measurements to guide responsiveness and reliability work.

## Evidence for performance claims

Publish comparisons only for equivalent work. State the task, the result the user gets and the limits of the claim. If a feature is missing or disabled on one side, disclose it beside the result and withhold any claim that depends on that feature. A faster folder listing supports a claim about that listing. It cannot establish whole-shell superiority or a general advantage for a programming language.

- **Match conditions.** Use the same hardware or restored VM image, Windows build, account, permissions, DPI, session, power plan, data, view, open windows and background workload. Record versions and settings. Separate cold starts from warm runs and standalone previews alongside Explorer from replacement-shell sessions.
- **Match search methods.** Compare indexed lookup with Windows indexed search and traversal with traversal. Match scope, filename or content criteria, and result completeness. Report index build time, storage, update cost and how quickly a renamed file becomes searchable. Test first use and repeat queries separately.
- **Measure the whole workload.** Include supporting processes, services and indexers on both sides. Define the memory measure, account for shared memory once and show component costs alongside system totals. Report startup, idle CPU, memory and wakeups over the same interval. Include work deferred until after the window appears.
- **Measure responsiveness.** In WinSxS and on large SMB shares, time the first usable rows and the completed listing separately. Measure input delay while scrolling. For Quick Nav, time finding a document, adjusting a setting and resuming work. Count lost selections, repeated searches and reopened windows.
- **Make results reproducible.** Publish the procedure, workload description, run count, individual timings, median and variation. Include failures and regressions. State which compatibility, security, accessibility and recovery checks ran and what remains unverified. Withdraw or correct claims when others cannot reproduce them.

## Public previews, testing and feedback

Testing and user feedback are the first priority when publishing Avalon. Each preview should make it easy to try a specific workflow, report what happened and see how the report was handled.

1. Publish the exact build, changes, known limitations, dependency table, recovery steps and a short list of tasks needing real-world testing. Include ordinary desktops, multi-monitor setups, Server RDP sessions, large folders and unreliable network shares.
2. Provide a public issue tracker and a short reporting template. Ask for the build, environment, steps, expected outcome and actual outcome. Accept reports about confusing interactions and lost context alongside crashes and performance issues. Keep diagnostics voluntary and let users redact paths and personal data.
3. Prioritise data loss, security, accessibility blockers, crashes and failed recovery. Reproduce reports, record test coverage and invite the reporter to verify the fix. Publish unresolved issues and retest results with the next build.

## Preview behaviour

### Standalone prototype

The standalone taskbar preview shows running windows by monitor, supports top and bottom docking, and offers two icon sizes. Its theme-tinted folder button opens a fresh Avalon window. The preview still refreshes window placement and the window list on a timer. The preview shows Avalon tabs as individual taskbar buttons. Clicking a tab activates its owning window and restores the saved tab view. Virtual-desktop behaviour, left and right docking, auto-hide and themed notification-area hosting remain preview implementation or verification work. The full Desktop and Server build profiles and outbound-traffic auditing also remain open.

### Explorer density and appearance

The standalone `shell-preview` build uses a muted charcoal palette, Segoe UI 9 pt, a 22-DIP Details image slot, and 24-DIP navigation items. The native ListView may add a pixel to the row pitch. The tab strip, toolbar, address bar, navigation divider, capacity indicators, and status strip use tighter spacing. The compact window uses square, opaque surfaces and immediate hover and press states.

### Controls and preferences

- **View → Full-row selection** is off by default in the compact build. With it off, selection, hover, and focus end at the rendered filename, with a four-DIP margin. Unused row space behaves as folder background.
- Drag a header divider to resize columns. Date modified, Type, and Size widths are stored in logical pixels. Name takes the remaining width. Minimum widths and window size can constrain the result.
- **View → Navigation pane** shows or hides Home, Recycle Bin, and This PC. A pinned Quick Access folder can be removed with **Unpin**. The OneDrive entry has its own hide command. Mapped drives and capacity indicators use the existing navigation data.
- Preferences are stored in `%APPDATA%\WinRust\explorer-view.txt`. The keys are `full_row_select`, `detail_columns` (Date modified, Type, Size), and `hidden_nav` (bits 0–2 for Home, Recycle Bin, and This PC).

### Rendering and large directories

The ListView remains virtual, and directory enumeration and the icon worker use their existing paths. The renderer measures filename widths only when hit-testing or painting a highlight that needs one. It keeps up to 2,048 measured names per window thread and clears them when the font or DPI changes. The ordinary folder icon uses a cached muted brush. Custom folder, application, and file-type icons still use the system image list. The compact marquee draws an outline without allocating a blend bitmap.

#### Source map for the density pass

Paths in this list are under `plugins/rust-explorer/src`.

- Theme and layout: `ui/look.rs`, `ui/mod.rs`, `ui/layout.rs`, `ui/paint.rs`, `ui/nav_paint.rs`, `ui/nav_pins.rs`, `ui/thumb_rename.rs`.
- Selection and file list: `ui/detail_hit.rs`, `ui/list_draw.rs`, `ui/list_proc.rs`, `ui/marquee.rs`, `handlers/mod.rs`.
- Preferences and controls: `ui/preferences.rs`, `ui/columns.rs`, `ui/frame.rs`, `viewmode.rs`.

### Properties

Right-click a filesystem item and choose Properties, or press Alt+Enter. The receiving pane owns a modeless Win32 sheet. A repeated request for the same selection brings it forward. Escape closes it. Ctrl+Tab switches pages. Tab, Space and Enter operate controls. F5 reloads clean data. Copy details copies the full displayed paths and values.

General shows logical and allocated sizes, item counts, dates and attributes. A background worker requests directory entries in batches, skips reparse points, flags partial results and stops between requests after close. The panel does not download cloud targets. Allocated space can be unavailable when a share does not provide it. Drive roots use capacity and free space instead of walking the entire drive.

Single-item rename and attribute edits commit on Apply or OK. A collision fails without replacing a sibling. Checkboxes affect that item alone. Advanced includes archive and indexing flags. A multi-selection is a read-only summary with an item list. Sharing shows SMB paths exposed by the local share table or the current network mapping. Security lists ownership and the Windows DACL, with allow (+) and deny (-) entries and access masks. These pages are read-only. Versions lists overwritten originals in this pane's Avalon session history. It does not query VSS or File History. Customize changes the folder's Avalon Quick access pin. Virtual non-filesystem items such as the Recycle Bin and portable devices retain provider-specific behavior.

QA covered the modeless window, multi-selection and ordinary files and folders, Unicode rename, hidden flags, collision refusal with flag rollback, enumeration across multiple buffers, reparse exclusions, and using a peer list while the popup stayed open. Additional VM coverage needed for mounted providers, multi-monitor mixed-DPI moves and translated labels.

### File conflicts and shell independence

Regular file copies by paste or drag into a folder use an inline conflict panel in the receiving pane. Skip is the keyboard default. Keep both chooses a free sibling name. Replace stages the incoming file beside the destination, checks the original metadata again and commits with ReplaceFileW. A reviewed batch contributes one entry to the receiving pane’s history. Escape cancels the batch before copying. For several conflicts the user can apply a decision to the remainder.

Filesystem copy drops onto a list or tab now share the paste worker and its queue. Dual-pane SMB to local QA used a 256 MiB fixture with a Unicode name. Both drag and clipboard paste showed RxProgress in the destination and matched SHA-256 at both ends. The tab target and a 22.9 GB transfer remain unverified.

#### SMB to a protected local folder

Avalon preflights normal filesystem cut, paste and drop batches on a worker. A folder conflict offers Merge, Skip, Keep both and Cancel. Merge preserves unrelated children. Replacing a file needs a separate decision. Applying a folder choice to the remaining folders never authorizes file replacement. A file/folder type mismatch allows skipping or keeping both. Avalon checks the source and destination again after review.

Protected local writes use a second in-pane approval with Cancel selected. When approval is needed, allow space in Local AppData for the incoming batch. Avalon stages the files under the current account. Windows IFileOperation receives local paths in one batch, with shell progress and error UI suppressed. The pre-copy callback checks each target against the approved decisions. Windows controls elevation. The operation never elevates Avalon. A crash or lock can leave staging data behind.

A fresh same-volume move can use a native rename. Merged or protected moves copy first and compare file contents before removing verified sources. Skipped entries remain at the source. Folder cleanup removes only empty directories. Source cleanup uses the original account. A source that cannot be removed stays in place. Use the recovery steps below for completed changes in a cancelled or interrupted operation.

Tested with a disposable SMB tree and a temporary local deny-create rule. Cancelling after Merge and Replace preserved both trees and peer focus. Restoring access after the inline decision allowed the local broker to complete a move. SHA-256 matched and an empty nested folder and an unrelated destination file were preserved. This host has UAC off.

#### Reversing a merge, overwrite or interrupted move

After the worker stops, focus the file list in the receiving pane and press **Ctrl+Z** once. **Ctrl+Y** reapplies the changes that were undone. If the transfer is still running, cancel it first and allow cleanup to finish. A partial batch gets one history entry for completed changes. There is no automatic rollback of a failed batch.

Avalon saves previous destination files under Local AppData before overwriting. A moved file's verified destination is its recovery source. Undo recreates missing source parents and files before undoing destination writes. Only directories created by the batch are candidates for empty-directory removal. Unrelated files and skipped entries stay where they are. Existing merged directories are never recursively removed. A later edit or a repopulated source name blocks replay. Check the pane status, resolve the conflict and retry the same shortcut. An interrupted replay keeps the remaining steps.

History is session-only and bounded by the pane's history stack. Keep that window open and keep both locations connected. Recovery uses disk space for overwritten originals, and replay may need another working copy for Redo. SHA-256 verification adds reads. The history index is in memory. There is no startup recovery after a crash or power failure. A protected replay may require UAC again. Reconstructing an SMB source uses the signed-in account.

Dual-pane QA used a temporary sharing lock on a local source. Cleanup failed after one source file was removed. Ctrl+Z restored the file, original destination bytes and empty child, leaving unrelated data intact. The SMB server allowed cleanup under the same lock. The interrupted SMB case and real UAC refusal still need VM coverage.

#### VM check with UAC enabled

1. Run the standalone preview normally. Create a disposable tree on SMB and a matching folder under a protected local test folder. Use two same-named test files of different contents, an empty subtree, a new file and a destination-only file. Record hashes.
2. Cut and paste the source folder. Choose Merge and Replace. Check the other pane can navigate. Decline in Avalon and verify both trees and the clipboard.
3. Repeat and approve in Avalon. Decline Windows consent. Check the source, destination, peer selection and queued work. Windows controls input on the secure desktop.
4. Retry and approve. Check destination hashes, the empty directory, preservation of the unrelated file and removal of transferred originals. Record any non-UAC Windows prompt as a defect.
5. Press Ctrl+Z in the destination file list. Verify the earlier source and target hashes, directory structure, and unrelated sibling. Press Ctrl+Y and verify the final state again. Change a destination file and verify Undo refuses to overwrite that newer edit.
6. Repeat by dragging with Shift, and with Skip and Keep both. A skipped source must remain. Check a late destination edit aborts the operation. Remove only the test fixtures.

### Remaining Explorer UI dependencies to remove before shell replacement

- Portable devices and some virtual drops still depend on provider UI.
- Permanent deletion, rename and named copy or move operations in sh/fileop.rs can still request Windows UI. Keep permanent deletion confirmation explicit when porting these.
- Audit errors, inaccessible paths, late collisions and protected destinations. Never suppress a confirmation by accepting an overwrite or permanent deletion automatically.
- Verify these paths with Explorer absent in an isolated VM. Keep system security consent intact.

## Usability and regression checks

The initial review covered the standalone folder window, dual pane and embedded Recycle Bin. Its network and desktop checks came from separate runs. Repeat the relevant cases on Server and over RDP before claiming support there.

### Navigation and dual-pane controls

- A single click between View and Details toggles dual pane. The button shows its state in both panes. The tooltip and View menu show the configured shortcut, which defaults to Ctrl+Shift+D.
- Splitting from Recycle Bin opens This PC alongside it. Ordinary folders still open alongside the same folder.
- Narrow panes compress the navigation controls to protect the address field. Recycle Bin actions have tooltips and the overflow menu identifies the bin.
- The folder refresh timer skips the virtual Recycle Bin, which has its own loader.

### File list and DPI verification

The native list-control tests check row pitch and filename bounds at 100%, 125%, and 150% DPI. Mouse smoke tests on the host exercised icon selection, clearing the selection from unused row space, starting a marquee from unused space, opening a background menu, and saving a resized column. The Windows title bar and Windows-supplied shell dialogs still follow native rendering. Live monitor-to-monitor DPI transitions and Server/RDP are outside this verification pass.

### Returning to work

**Retest status.** The four failures below were observed in an earlier build. The later local preview passed all four cases. Keep them as regression tests. Check the current implementation before acting on the original source findings.

Tested the active-pane preview with an isolated profile and three local folders. A and C were empty. B contained 140 numbered text files. The checks used the window's navigation and toolbar messages and read the list's top index, row count and selection count. They exercised the commands directly, without testing physical key bindings.

### Original failures and expected behaviour

| Priority | Steps and observed result | Expected behavior |
|---|---|---|
| 1 | Go from A to B. Open a second tab and go to C. Return to the first tab and press Back. It opens C. | Back opens A. Each tab owns its own Back and Forward history. |
| 2 | Search B for `item137`. Switching to another tab and back changes one result into all 140 rows. Refreshing the search independently does the same. | Preserve the query, scope and selected result on return. Refresh repeats the current search. |
| 3 | In B, select the last item with End. Visit C and go Back. The top row index changes from 118 to 0 and the selection disappears. | Restore the selected file and its position. If the file disappeared, keep a nearby surviving row in view. |
| 4 | Select the last item in B and refresh the unchanged folder. The top index stays at 118 but the selection count falls from one to zero. | Keep surviving selections by path. Never transfer a selection to an unrelated file that took its row number. |

**Control case.** Switching away from an ordinary folder tab and back restored top index 118 and one selected item. Use that behavior as the baseline for Back and Refresh. In the earlier split test the active pane also retained its selection and scroll position.

### Original source findings to recheck

- **History and Back.** In state.rs one history belongs to the browser. In navigate/tabs.rs switching tabs calls load, which records another visit in listing/load.rs. Give each tab its own history and save its working view before moving. Keep the existing child highlight when going Up without a saved view. Test Forward and failed loads as well as Back.
- **Search.** navigate/tabs.rs skips search selections and scroll positions. listing/load.rs clears search before it knows whether a directory read succeeded. Save the query and scope with the tab and commit the next view only after successful navigation. Avoid automatically repeating an expensive network scan on every tab switch.
- **Refresh and background work.** listing/rows.rs already restores surviving selections on automatic refresh. Manual refresh clears them in listing/load.rs. In wndproc.rs the job completion handler calls reload on the current location, even if the user changed tabs. A copy finishing during a different search could therefore clear it. This last case is a source finding. Verify with a delayed copy, then update only affected locations and defer inactive views until needed.

For QA, repeat with the other pane active and with a search field accepting text. Check the selected path, scroll anchor and input focus after each step. No large SMB share or server session was exercised in this pass.

### Later navigation and local copy results

The four reproduction cases below were repeated in a local Windows preview. Back in tab one returned to A after visiting C in tab two. Forward, ordinary Back and Refresh restored B at top index 118 with one selection. The one-hit search survived a tab switch and explicit refresh.

A debug-only test driver started the native copy worker on generated local files without using the clipboard. Two transfers of 1,800 files each completed while a one-hit search was selected in another tab and then in another pane. The progress child began hidden. Opening it, pausing, returning to work and resuming preserved the result and selection. SHA-256 comparisons matched the source contents. The driver was removed before the release build. This test isolates the native worker and completion path. It does not cover clipboard negotiation, shell-provider fallback, network shares or RDP.

### SMB clipboard and dual-pane focus

The standalone release copied one 256 MiB random file to a unique folder on the Home SMB 3.1.1 share using Ctrl+C and Ctrl+V. The test checked the single file on the clipboard before pasting, restored the original text clipboard and used mouse input for the progress tab and Pause/Resume.

The first run lost keyboard focus to the progress panel. After the fix the right search edit retained focus when the left progress tab opened, paused, resumed and closed. Typed characters appeared in the same field during pause, after resume and after completion. The query, single result and selected row survived. Progress stayed at 104 MiB in two captures more than a second apart. The destination file was preallocated, so its apparent size alone could not confirm a pause. Source and destination SHA-256 hashes matched. The temporary remote file and folder were removed.

### Reverse panes and reconnecting an SMB copy

The right pane pasted a 256 MiB random local file to the Home SMB share using Ctrl+C and Ctrl+V. While the left search box had focus, opening progress, clicking Pause and Resume, and finishing retained the one matching result, selection and typed input. SHA-256 matched and the disposable directory was removed.

The previous preview failed after its SMB handle was lost. It showed a modal error and the preallocated destination had the expected length but a different hash. For the new release, a separate disposable SMB 3.1.1 loopback share was withdrawn during an active 512 MiB write, then published again at the same path. The actual Home share stayed online. The server retained 144 MiB. Avalon showed 143 MiB confirmed, compared the prefix with the locked source and wrote 369 MiB after reconnection. SHA-256 matched. The other search field took typed input during the outage and after reconnect, with zero focus changes in 24 samples. The test removed its temporary share and data and restored the clipboard.

Recovery covers one ordinary local file of at least 8 MiB copied to a UNC or mapped network destination through the native copier. The five-minute retry budget applies per stall, subject to Windows I/O timeouts. A surviving matching staging file and the original running transfer are required. Restarting Explorer, server failover, moves, directory trees, files with alternate data streams and shell-managed transfers are outside this test. Never trust a partial file by size alone.

**Coverage still needed.** The later tests cover reversed panes and one interrupted local-to-SMB copy. Repeat over RDP and test interruption during an SMB move separately. File length alone cannot verify a transfer.

### Other usability findings

Recheck the following findings against the target build. Only the split-pane collapse behaviour is explicitly marked resolved in this list.

1. **Toolbar commands disappear in a split.** Below 900 logical pixels, the folder toolbar drops the entire customizable command group. At the smallest sizes New also disappears. A user who put Copy first loses it even when one button fits. Keep as many commands as fit in the chosen order, and put the remainder under More. Verify at 350, 600, 900 and 980 logical pixels with a custom order. See ui/layout.rs and ui/toolbar.rs.
2. **Resolved in the active-pane preview.** Collapsing keeps the focused browser in place. Reopening restores both live browsers and their previous divider ratio. Test both directions using different folders, multiple tabs and a selected item.
3. **View mixes browsing with setup.** Changing row selection, managing navigation shortcuts, editing toolbar commands and choosing colors all share the view selector. Keep view modes and pane toggles immediately accessible. Give persistent settings one named entry and retain direct shortcuts for frequent changes. See viewmode.rs.
4. **Search changes meaning across locations.** Recycle Bin filters loaded items while folder search supports scope changes. Keep the scope visible or accessible by keyboard when the pane becomes narrow. Verify that a filtered Restore found and a whole-bin Empty command clearly distinguish their targets before confirmation. See recycle/embedded.rs, recycle/ui.rs and ui/layout.rs.
5. **Idle work needs measurement.** Each ordinary browser starts a 1.5-second refresh timer. The refresh path skips UNC and remote drives, but local folders still check metadata. Compare idle wakeups in one and two panes and time first usable rows in WinSxS and on SMB before changing the refresh strategy. See handlers/mod.rs and listing/rows.rs.

The reviewed toolbar, View menu and Recycle Bin commands contained no ads, recommendations or upsells. File-operation confirmations and unavailable-location errors still need a decision or acknowledgement. This review did not exercise third-party shell extension dialogs.

## Performance and compatibility evidence

These are historical engineering measurements. The density comparison used two Avalon builds. The copy comparison measured file-operation engines. Neither establishes the total cost of replacing the Windows shell. Apply the [publication requirements](#evidence-for-performance-claims) before making a public claim.

### WinSxS density and scrolling

Three warm, alternating runs on the Windows 10 host opened the same WinSxS listing and performed 60 line-scroll messages with repaint. Each build also had one 4.5-second idle CPU sample after scrolling. These are local smoke measurements and do not establish cold-start or long-idle behavior.

| Measurement | Previous build | Compact build |
| --- | ---: | ---: |
| Fully visible rows in a 1,000 × 850 px window | 16 | 31 |
| Median startup to a populated WinSxS list | 193.9 ms | 197.3 ms |
| Median elapsed time for 60 line scrolls | 61.9 ms | 48.5 ms |
| Median working set after scrolling | 28.7 MiB | 28.6 MiB |
| Observed idle CPU | 0.00% | 0.00% |

WinSxS contained 14,739 entries on this host. The compact build also opened a 16,000-file fixture in 218.6 ms and completed its 60-line scroll pass in 47.6 ms. The active Explorer shell and monitor work areas stayed intact during the comparison.

### Opt-in tests and local copy comparison

The optimized shell preview ran all four ignored tests serially. RX_BENCH was an empty local NTFS directory. RX_LIVE contained 146 Explorer Rust sources and four fixtures including an empty file, a UTF-8 filename, and 8 MiB of random data. The live ZIP test passed after renaming the Unicode fixture to ASCII and enabling RemoteSigned for the test subprocess so Windows PowerShell could load Microsoft.PowerShell.Archive. Both environment variables were supplied explicitly. No persistent policy change was made.

| Local copy | Windows IFileOperation, seconds | Avalon, seconds | Median time ratio, Windows / Avalon |
|---|---|---|---|
| 5,000 small files | 5.16, 5.09, 4.97 | 1.16, 1.12, 1.15 | 4.43 |
| 1 GiB file | 0.23, 0.21, 0.21 | 0.21, 0.18, 0.19 | 1.11 |

The benchmark runs Windows first and reports elapsed time to two decimal places. It measures the engines on synthetic data with normal caching. The 1 GiB copies from both engines matched the source by SHA-256. Results are not SMB measurements.

In the passing run, 150 files matched across all three extractors (450 checks). Avalon took 36.4 ms, Windows tar 47.0 ms and PowerShell Expand-Archive 1.81 s including startup. The separate compression benchmark on 7,838,968 bytes of Rust source took 93.2 ms for Avalon and 68.6 ms for the Rust zip crate, with 2,399,989 and 2,379,465 output bytes respectively. Avalon measured raw DEFLATE, the crate a one-entry ZIP.

**Open issue.** The stock Windows tar (bsdtar 3.8.9) rejected the original café-東.txt name with the unreadable filename error. A Python-created control ZIP failed for that same name. PowerShell extracted all 150 original files byte for byte, and the original ZIP passed CRC verification. The first live_zip run stopped before the Avalon extraction stage. Retain this Unicode case for separate compatibility testing.
