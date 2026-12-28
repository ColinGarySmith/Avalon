# Run on an interactive Windows desktop at 100% scaling. Leave input free.
# Uses an isolated profile and sample folders. Recycle Bin contents are only read.
param(
    [ValidateSet("Right", "Left")][string]$BinSide = "Right",
    [string]$Preview = (Join-Path $PSScriptRoot "../target/release/rust-explorer.exe")
)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
[void][IO.Directory]::CreateDirectory((Join-Path $pwd.Path 'target'))
Add-Type -AssemblyName System.Drawing
Add-Type 'using System; using System.Runtime.InteropServices; public static class Shot {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); }'
[void][Shot]::SetProcessDPIAware()
Add-Type -AssemblyName System.Windows.Forms
Add-Type 'using System;using System.Runtime.InteropServices;public class Rx {
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
[DllImport("user32.dll")] public static extern IntPtr FindWindowEx(IntPtr h,IntPtr after,string cls,string title);
[DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h,int msg,int w,int l);

[DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h,int x,int y,int w,int a,bool b);
[DllImport("user32.dll")] public static extern void mouse_event(int f,int a,int b,int c,int d);
}'
Add-Type 'using System;using System.Runtime.InteropServices; public class Dual{

[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
}'
Add-Type 'using System;using System.Runtime.InteropServices;public class Find{[DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p,IntPtr a,string c,IntPtr t);}'
function child($parent,$cls){
 [Find]::FindWindowEx($parent,0,$cls,0)
}
function bounds($win){
 $rect=New-Object Shot+RECT
 [void][Shot]::GetWindowRect($win,[ref]$rect)
 $rect
}
Add-Type 'using System;using System.Runtime.InteropServices;public class Addr{[DllImport("user32.dll",CharSet=CharSet.Unicode)]public static extern IntPtr SendMessage(IntPtr h,int m,int w,string s);}'

Add-Type 'using System;using System.Runtime.InteropServices;public class QA {
 [DllImport("user32.dll")] public static extern bool IsChild(IntPtr h,IntPtr c);
}'
function clickQA($control,$x,$y){
 if($control -eq 0 -or ![QA]::IsChild($h,$control)){throw 'invalid control'}
 [void][Pop2]::PostMessageW($control,0x201,[intptr]1,(($y -shl 16)+$x))
 [void][Pop2]::PostMessageW($control,0x202,[intptr]0,(($y -shl 16)+$x))
 start-sleep -Milliseconds 85
}
function addrQA($pane,$path){
 $e=child (child $pane RxChrome) Edit
 [void][Rx]::SendMessage($pane,0x8003,5,0)
 [void][Addr]::SendMessage($e,12,0,$path)
 [void][Rx]::SendMessage($pane,0x8001,13,0)
 Start-Sleep -Milliseconds 350
}


$base = (New-Item -Type Directory -Path ("target/bin-split-qa-" + [guid]::NewGuid().ToString('N'))).FullName
$exe = (Resolve-Path -LiteralPath $Preview).Path
$root = Join-Path $base 'Studio'
foreach ($name in 'Design', 'Documents', 'Photos', 'Projects') {
    [void][IO.Directory]::CreateDirectory((Join-Path $root $name))
}
"Fixture: $base"
$oldAppData = $env:APPDATA
$cursor=[Windows.Forms.Cursor]::Position
$env:APPDATA=$base
New-Item -Type Directory "$base\WinRust" |Out-Null
Set-Content "$base\WinRust\explorer-view.txt" @('action_column = false','quick_nav_width = 191','hidden_nav = 8','detail_columns = 230, 140, 90','bin_columns = 310, 160, 100','bin_sort = 2, false') -Encoding ascii
Set-Content "$base\WinRust\rust-explorer-pins.txt" '# WinRust Quick access v1' -Encoding ascii
Set-Content "$base\WinRust\quick-access-onedrive-hidden.txt" 'hidden' -Encoding ascii
$p=Start-Process -FilePath $exe -ArgumentList '--new-window',('"' + $root + '"') -PassThru
try{
 Start-Sleep -Milliseconds 1430
 $h=$p.MainWindowHandle
 if(!$h.ToInt64()){throw 'no preview'}
 [void][Rx]::MoveWindow($h,23,20,1240,520,$true)
 [void][Rx]::SetForegroundWindow($h)
 Start-Sleep -Milliseconds 550
 Add-Type 'using System;using System.Runtime.InteropServices;public class Pop2{[DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h,int m,IntPtr w,int l);[DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr h,int m,int w,int l);}'
 $list=child $h SysListView32
 function goQA($win,$x,$y){
  $a=bounds $win
  [Windows.Forms.Cursor]::Position=[drawing.point]::new(($a.L+$x),($a.T+$y))
  start-sleep -milliseconds 145
  clickQA $win $x $y
  start-sleep -milliseconds 400
 }
 Add-Type 'using System;using System.Runtime.InteropServices;public class SplitQA {
   [StructLayout(LayoutKind.Sequential)]public struct XY{public int x,y;}
   [DllImport("user32.dll")]public static extern bool ClientToScreen(IntPtr w,ref XY pt);
   [DllImport("user32.dll")]public static extern bool ShowWindow(IntPtr w,int cmd);
   [StructLayout(LayoutKind.Sequential)]public struct RECT{public int L,T,R,B;}
   [DllImport("user32.dll")]public static extern bool GetClientRect(IntPtr w,out RECT rc);
 }' -ReferencedAssemblies @()
 function uiQA($hw,$action,$arg=0) {
   [void][Pop2]::SendMessageW($hw,0x8004,$action,$arg)
   Start-Sleep -Milliseconds 350
 }
 function headQA($lv){[Pop2]::SendMessageW($lv,0x101f,0,0)}
 function widthsQA2($lv){0..3|ForEach-Object{[Pop2]::SendMessageW($lv,0x101d,$_,0).ToInt64()}}
 function posQA($widths,$i){$x=0;for($k=0;$k -lt $i;$k++){$x+=$widths[$k]};return $x}
 function sortQA($lv,$i){
   $w=@(widthsQA2 $lv)
   if($w[$i] -lt 12){throw 'Cannot click a hidden header'}
   goQA (headQA $lv) ((posQA $w $i)+[int]($w[$i]/2)) 10
 }
 function headerDragQA($lv,$i,$delta){
   $w=@(widthsQA2 $lv)
   $hh=headQA $lv
   $x=(posQA $w ($i+1))-1
   $pt=(10 -shl 16)+$x
   [void][Pop2]::SendMessageW($hh,0x201,1,$pt)
   [void][Pop2]::SendMessageW($hh,0x200,1,$pt+$delta)
   [void][Pop2]::SendMessageW($hh,0x202,0,$pt+$delta)
   Start-Sleep -Milliseconds 330
 }
 function dragSplitQA($target){
   $origin=New-Object SplitQA+XY
   [void][SplitQA]::ClientToScreen($h,[ref]$origin)
   $r=New-Object SplitQA+RECT
   [void][SplitQA]::GetClientRect($h,[ref]$r)
   $at=(bounds $right).L-$origin.x-3
   $pt=(330 -shl 16)
   [void][Pop2]::SendMessageW($h,0x201,1,$pt+$at)
   [void][Pop2]::SendMessageW($h,0x200,1,$pt+$target)
   [void][Pop2]::SendMessageW($h,0x202,0,$pt+$target)
   Start-Sleep -Milliseconds 420
   $actual=(bounds $right).L-$origin.x-6
   $expected=[Math]::Min($r.R-6-350,[Math]::Max(350,$target))
   if([Math]::Abs($actual-$expected) -gt 2){throw "Splitter did not reach $expected px, actual $actual"}
 }
 function listsFitQA($stage) {
   $bh=bounds (headQA $binList)
   $nh=bounds (headQA $normalList)
   if($bh.T -ne $nh.T -or $bh.B -ne $nh.B){throw "$stage header bands do not align"}
   foreach($lv in $binList,$normalList){
     $box=New-Object SplitQA+RECT
     [void][SplitQA]::GetClientRect($lv,[ref]$box)
     $widths=@(widthsQA2 $lv)
     if(($widths|Measure-Object -Sum).Sum -gt $box.R -or ($widths|Where-Object {$_ -le 0})){
       throw "$stage list width mismatch: $widths in $($box.R) px"
     }
   }
 }
 function prefsLineQA($key){
   @((Get-Content "$base\WinRust\explorer-view.txt") | Where-Object {$_ -like "$key = *"})[0]
 }
 function folderSortQA {
   $line=Get-Content "$base\rust-explorer\folders.txt"|Where-Object {$_.EndsWith("`t"+$root)}
   if($line){return ($line -split "`t")[0]}
 }
 [io.file]::WriteAllText("$root\test-alpha.txt",'a')
 [io.file]::WriteAllText("$root\test-zulu.csv",'zz')
 function enterDetailsQA($lv,$hostPane){
   [void][Pop2]::PostMessageW($hostPane,0x8004,8,0)
   Start-Sleep -Milliseconds 350
   if(!(child ([intptr]0) '#32768').ToInt64()){throw 'View menu missing'}
   $pop=child ([intptr]0) '#32768'
   $box=bounds $pop
   $bitmap=[Drawing.Bitmap]::new(($box.R-$box.L),($box.B-$box.T))
   $g2=[Drawing.Graphics]::FromImage($bitmap)
   $g2.CopyFromScreen($box.L,$box.T,0,0,$bitmap.Size)
   $bitmap.Save("$base\normal-view.png")
   $g2.Dispose()
   $bitmap.Dispose()
   [Windows.Forms.Cursor]::Position=[drawing.point]::new(($box.L+65),($box.T+192))
   Start-Sleep -Milliseconds 110
   [Rx]::mouse_event(2,0,0,0,0)
   [Rx]::mouse_event(4,0,0,0,0)
   Start-Sleep -Milliseconds 500
   if((@(widthsQA2 $lv))[1] -le 0){throw 'Normal folder did not enter Details'}
 }
 if($BinSide -eq 'Right'){
   enterDetailsQA $list $h
 }else{uiQA $h 20 3}
 uiQA $h 30
 $right=child $h RustExplorer
 if(!$right.ToInt64()){throw 'Right pane did not start'}
 if($BinSide -eq 'Right'){
   uiQA $right 20 3
   $binHost=$right
   $normalHost=$h
 }else{
   addrQA $right $root
   $other=child $right SysListView32
   enterDetailsQA $other $right
   $binHost=$h
   $normalHost=$right
 }
 $binList=child (child $binHost RxBinPane) SysListView32
 $normalList=child $normalHost SysListView32
 if(!$binList.ToInt64() -or !$normalList.ToInt64()){throw 'Split list missing'}
 dragSplitQA 618
 listsFitQA 'center'
 headerDragQA $normalList 1 17
 sortQA $normalList 1
 if((folderSortQA) -ne '1 1'){throw "Normal folder sort did not become Date ascending: $(folderSortQA)"}
 $normalCenter=@(widthsQA2 $normalList) -join ','
 $normalSaved=prefsLineQA 'detail_columns'
 $binCenter=@(widthsQA2 $binList) -join ','
 function normalUnchangedQA {
   if((prefsLineQA 'detail_columns') -ne $normalSaved -or (folderSortQA) -ne '1 1'){
      throw 'Bin operation changed normal folder preferences'
   }
 }
 foreach($dest in 350,880,460,775,618){
   dragSplitQA $dest
   listsFitQA "split $dest"
   normalUnchangedQA
 }
 if((@(widthsQA2 $normalList)-join ',') -ne $normalCenter -or (@(widthsQA2 $binList)-join ',') -ne $binCenter){
   throw 'Preferred widths did not return at the centered split'
 }
 "$BinSide Bin: both directions and minimum widths passed, header bands aligned and both preferred layouts recovered"
 # Give the Bin more room for a real header edit.
 dragSplitQA $(if($BinSide -eq 'Right'){385}else{847})
 $priorBinWidths=prefsLineQA 'bin_columns'
 headerDragQA $binList 1 19
 if((prefsLineQA 'bin_columns') -eq $priorBinWidths){throw 'Bin header drag did not save'}
 sortQA $binList 0
 if((prefsLineQA 'bin_sort') -ne 'bin_sort = 0, true'){throw 'Bin Name ascending failed'}
 normalUnchangedQA
 $binSaved=prefsLineQA 'bin_columns'
 $binWidthBefore=@(widthsQA2 $binList)-join ','
 uiQA $binHost 7
 if((@(widthsQA2 $binList)-join ',') -ne $binWidthBefore){throw 'Refresh changed the Bin widths'}
 uiQA $binHost 4
 uiQA $binHost 5
 if(![Dual]::IsWindowVisible((child $binHost RxBinPane)) -or (@(widthsQA2 $binList)-join ',') -ne $binWidthBefore){
   throw 'Back and Forward lost the Bin view or widths'
 }
 normalUnchangedQA
 dragSplitQA 618
 listsFitQA 'center after Bin changes'
 if((@(widthsQA2 $normalList)-join ',') -ne $normalCenter){throw 'Bin changes altered rendered normal widths'}
 # Clicking the loaded Date column again must flip the existing sort.
 sortQA $normalList 1
 if((folderSortQA) -ne '1 0'){throw 'Normal Date sort did not remain active across Bin changes'}
 if((prefsLineQA 'bin_columns') -ne $binSaved -or (prefsLineQA 'bin_sort') -ne 'bin_sort = 0, true'){
   throw 'Normal folder sort changed the Bin preferences'
 }
 "$BinSide Bin: independent header resize and sort passed in both directions, including Bin refresh and Back/Forward"
 # Each Bin header may change its own sort, including both directions.
 foreach($c in 1,2,3,0){
   $asc=$c -lt 2
   sortQA $binList $c
   if((prefsLineQA 'bin_sort') -ne "bin_sort = $c, $($asc.ToString().ToLowerInvariant())"){throw "Unexpected initial sort for Bin column $c"}
   sortQA $binList $c
   if((prefsLineQA 'bin_sort') -ne "bin_sort = $c, $((!$asc).ToString().ToLowerInvariant())"){throw "Sort did not reverse for Bin column $c"}
   if((folderSortQA) -ne '1 0'){throw 'Bin sort changed the normal folder sort'}
 }
 $stableNormal=@(widthsQA2 $normalList)-join ','
 $stableBin=@(widthsQA2 $binList)-join ','
 [void][SplitQA]::ShowWindow($h,3)
 Start-Sleep -Milliseconds 600
 listsFitQA 'maximized'
 [void][SplitQA]::ShowWindow($h,9)
 Start-Sleep -Milliseconds 560
 listsFitQA 'restored'
 if((@(widthsQA2 $normalList)-join ',') -ne $stableNormal -or (@(widthsQA2 $binList)-join ',') -ne $stableBin){
   throw 'Maximize and restore changed preferred layouts'
 }
 # Collapse to either active pane. Header clicks give that pane focus.
 foreach($active in $normalHost,$binHost){
   if($active -eq $binHost){goQA $binList 34 40}else{goQA $normalList 22 40}
   uiQA $active 30
   $expanded=if($active -eq $binHost){$binList}else{$normalList}
   $peer=if($active -eq $binHost){$normalList}else{$binList}
   $expBox=bounds $expanded
   $hiddenBox=bounds $peer
   if(![Dual]::IsWindowVisible($expanded) -or ($expBox.R-$expBox.L) -lt 900 -or ([Dual]::IsWindowVisible($peer) -and ($hiddenBox.R-$hiddenBox.L) -gt 15)){
     throw "Collapse did not keep the active pane, expanded width $($expBox.R-$expBox.L), peer width $($hiddenBox.R-$hiddenBox.L)"
   }
   uiQA $active 30
   listsFitQA 'expanded to split'
   if((@(widthsQA2 $normalList)-join ',') -ne $stableNormal -or (@(widthsQA2 $binList)-join ',') -ne $stableBin){
     throw 'Collapse and reopen changed either layout'
   }
 }
 "$BinSide Bin: all four sort columns, maximize/restore, and collapse/reopen from either active pane passed"
 [void]$p.CloseMainWindow()
 if(!$p.WaitForExit(3500)){throw 'First instance did not exit'}
 $p=Start-Process -FilePath $exe -ArgumentList '--new-window',('"' + $root + '"') -PassThru
 Start-Sleep -Milliseconds 1450
 $h=$p.MainWindowHandle
 if(!$h.ToInt64()){throw 'No restarted preview'}
 [void][Rx]::MoveWindow($h,23,20,1240,520,$true)
 [void][Rx]::SetForegroundWindow($h)
 Start-Sleep -Milliseconds 480
 if($BinSide -eq 'Right'){
   enterDetailsQA (child $h SysListView32) $h
 }else{uiQA $h 20 3}
 uiQA $h 30
 $right=child $h RustExplorer
 if($BinSide -eq 'Right'){
   uiQA $right 20 3
   $binHost=$right
   $normalHost=$h
 }else{
   addrQA $right $root
   enterDetailsQA (child $right SysListView32) $right
   $binHost=$h
   $normalHost=$right
 }
 $binList=child (child $binHost RxBinPane) SysListView32
 $normalList=child $normalHost SysListView32
 dragSplitQA 618
 listsFitQA 'restarted'
 if((@(widthsQA2 $normalList)-join ',') -ne $stableNormal -or (@(widthsQA2 $binList)-join ',') -ne $stableBin){
   throw "Restart did not recover rendered widths: folder $(widthsQA2 $normalList) vs $stableNormal, Bin $(widthsQA2 $binList) vs $stableBin"
 }
 sortQA $normalList 1
 sortQA $binList 0
 if((folderSortQA) -ne '1 1' -or (prefsLineQA 'bin_sort') -ne 'bin_sort = 0, true'){
   throw 'Restored normal and Bin sort directions did not independently reverse'
 }
 "$BinSide Bin: both sets of rendered widths and active sort directions recovered after restart"
} finally {
    $env:APPDATA = $oldAppData
    [Windows.Forms.Cursor]::Position = $cursor
    if ($p -and !$p.HasExited) {
        [void]$p.CloseMainWindow()
        [void]$p.WaitForExit(3500)
    }
}
