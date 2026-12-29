# Run in a fresh interactive PowerShell process with a 100% DPI desktop.
# This test drives the mouse and keyboard. It uses only disposable, local folders.
param([ValidateSet('Skip','KeepBoth','Replace')][string]$Decision='Skip',
      [string]$Preview = (Join-Path $PSScriptRoot '../../Avalon-Latest/rust-explorer.exe'))
$ErrorActionPreference='Stop'
$Operation='Move'
$Merge=$true
Set-Location (Split-Path $PSScriptRoot -Parent)
[void][IO.Directory]::CreateDirectory((Join-Path $pwd.Path 'target'))
Add-Type -AssemblyName System.Drawing
Add-Type 'using System; using System.Runtime.InteropServices; public static class Shot {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); }'
[void][Shot]::SetProcessDPIAware()
Add-Type -AssemblyName System.Windows.Forms
Add-Type 'using System;using System.Runtime.InteropServices;public class Rx {
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
[DllImport("user32.dll")] public static extern IntPtr FindWindowEx(IntPtr h,IntPtr after,string cls,string title);
[DllImport("user32.dll")] public static extern int GetWindowThreadProcessId(IntPtr h,out int id);
[DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h,int msg,int w,int l);

[DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h,int x,int y,int w,int a,bool b);
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h,int n);
[DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern void mouse_event(int f,int a,int b,int c,int d);
[DllImport("user32.dll")] public static extern int GetWindowRgn(IntPtr h,IntPtr r);
[DllImport("gdi32.dll")] public static extern IntPtr CreateRectRgn(int a,int b,int c,int d);
[DllImport("gdi32.dll")] public static extern bool DeleteObject(IntPtr o);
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
function msg($win,$m,$w,$x,$y){
 [void][Rx]::SendMessage($win,$m,$w,(($y -shl 16)+$x))
}
Add-Type 'using System;using System.Runtime.InteropServices;public class Addr{[DllImport("user32.dll",CharSet=CharSet.Unicode)]public static extern IntPtr SendMessage(IntPtr h,int m,int w,string s);}'

Add-Type 'using System;using System.Runtime.InteropServices;public class QA {
 [StructLayout(LayoutKind.Sequential)] public struct Info { public int size,flags; public IntPtr active,focus,capture,owner,move,caret;public int a,b,c,d;}
 [DllImport("user32.dll")] public static extern bool GetGUIThreadInfo(int id,ref Info i);
 [DllImport("user32.dll")] public static extern uint GetClipboardSequenceNumber();
 [DllImport("user32.dll",CharSet=CharSet.Unicode)]public static extern IntPtr SendMessage(IntPtr h,int m,int w,System.Text.StringBuilder s);
 [DllImport("user32.dll")]public static extern bool IsChild(IntPtr h,IntPtr c);
}'
function focusQA {
 $info=New-Object QA+Info
 $info.size=[Runtime.InteropServices.Marshal]::SizeOf($info)
 if(![QA]::GetGUIThreadInfo(0,[ref]$info)){throw 'no GUI focus'}
 $info.focus
}
function keyQA($control,$keys){
 if([Rx]::GetForegroundWindow() -ne $h -or (focusQA) -ne $control){throw "unexpected focus before $keys actual=$(focusQA) expected=$control"}
 if($control -eq $re) {
 $vk=@{'{END}'=35;'{BS}'=8;'x'=88;'y'=89;'z'=90}[$keys]
 if(!$vk){throw 'unhandled test key'}
 [MouseQA]::keybd_event($vk,0,0,[UIntPtr]::Zero)
 [MouseQA]::keybd_event($vk,0,2,[UIntPtr]::Zero)
 }else{[Windows.Forms.SendKeys]::SendWait($keys)}
 if($control -eq $re){Start-Sleep -Milliseconds 100}
}
Add-Type 'using System;using System.Runtime.InteropServices;public class MouseQA{
[DllImport("user32.dll")]public static extern void keybd_event(byte v,byte c,uint f,UIntPtr e);
[StructLayout(LayoutKind.Sequential)]public struct XY{public int x,y;}
[DllImport("user32.dll")]public static extern IntPtr WindowFromPoint(XY p);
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

function shotArchive($win,$name){
 $r=bounds $win
 $bmp=New-Object Drawing.Bitmap ($r.R-$r.L),($r.B-$r.T)
 $g=[Drawing.Graphics]::FromImage($bmp)
 $dc=$g.GetHdc()
 [void][Shot]::PrintWindow($win,$dc,2)
 $g.ReleaseHdc($dc)
 $bmp.Save("$base\$name.png")
 $g.Dispose()
 $bmp.Dispose()
}
function rows($l){[Rx]::SendMessage($l,0x1004,0,0).ToInt64()}
function dbl($list,$x,$y){
 clickQA $list $x $y
 clickQA $list $x $y
 Start-Sleep -Milliseconds 340
}
function dragQA($a,$b,$srcY=36){
 $u=bounds $a
 $v=bounds $b
 $pt=New-Object MouseQA+XY
 $pt.x=$u.L+207
 $pt.y=$u.T+$srcY
 [Windows.Forms.Cursor]::Position=[Drawing.Point]::new($pt.x,$pt.y)
 Start-Sleep -Milliseconds 90
 if([Rx]::GetForegroundWindow() -ne $h -or [MouseQA]::WindowFromPoint($pt) -ne $a -or ![QA]::IsChild($h,$a)){throw "source changed $([Rx]::GetForegroundWindow()) $h"}
 $endX=$v.L+40
 $endY=$v.T+34
 $target=New-Object MouseQA+XY
 $target.x=$endX;$target.y=$endY
 if([MouseQA]::WindowFromPoint($target) -ne $b -or ![QA]::IsChild($h,$b)){throw 'destination changed'}
 [Rx]::mouse_event(2,0,0,0,0)
 try{
  foreach($d in 1..22){
   [Windows.Forms.Cursor]::Position=[Drawing.Point]::new(($pt.x+[int](($endX-$pt.x)*$d/22)),($pt.y+[int](($endY-$pt.y)*$d/22)))
   Start-Sleep -Milliseconds 34
  }
  Start-Sleep -Milliseconds 160
 }finally{[Rx]::mouse_event(4,0,0,0,0)}
}


$ErrorActionPreference = 'Stop'
$base=(New-Item -Type Directory -Path ("target\nav-"+[guid]::NewGuid().ToString('N'))).FullName
"fixture=$base"

$exe=(Resolve-Path -LiteralPath $Preview).Path

$id='Avalon-QA-'+[guid]::NewGuid().ToString('N')
$root="$base\Source"
$fixture="$base\Destination"
"$Operation $Decision $id"
[void](New-Item -Type Directory -Path $root -ErrorAction Stop)
[void](New-Item -Type Directory -Path $fixture -ErrorAction Stop)
$dst="$fixture\Incoming\Episodes"
[void][IO.Directory]::CreateDirectory($dst)
[void][IO.Directory]::CreateDirectory("$root\Projects\Season 11")

$src="$root\Projects\Season 11\Bundle"
[void][IO.Directory]::CreateDirectory("$src\Nested\Empty")
$file="$src\Move-proof.txt"
[IO.File]::WriteAllText($file,[guid]::NewGuid().ToString('N'))
[IO.File]::WriteAllText("$src\Nested\Child.txt",'nested proof')
$hash=(Get-FileHash -LiteralPath $file).Hash
$size=(get-item -LiteralPath $file).Length
$dest="$dst\Bundle\Move-proof.txt"
if($Merge){
 [void][IO.Directory]::CreateDirectory("$dst\Bundle")
 [IO.File]::WriteAllText($dest,'old destination')
 $oldHash=(Get-FileHash -LiteralPath $dest).Hash
 [IO.File]::WriteAllText("$dst\Bundle\Keep.txt",'original')
}
$cursor=[Windows.Forms.Cursor]::Position
$env:APPDATA=$base
New-Item -Type Directory "$base\WinRust" |Out-Null
Set-Content "$base\WinRust\explorer-view.txt" @('action_column = false','quick_nav_width = 165') -Encoding ascii
$p=Start-Process -FilePath $exe -ArgumentList '--new-window',('"' + $root + '"') -PassThru
try{
 Start-Sleep -Milliseconds 1430
 $h=$p.MainWindowHandle
 if(!$h.ToInt64()){throw 'no preview'}
 [void][Rx]::MoveWindow($h,23,20,1280,690,$true)
 [void][Rx]::SetForegroundWindow($h)
 Start-Sleep -Milliseconds 550
 Add-Type 'using System;using System.Runtime.InteropServices;public class Pop2{[DllImport("user32.dll")]public static extern IntPtr GetDlgItem(IntPtr h,int id);[DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h,int m,IntPtr w,int l);[DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr h,int m,int w,int l);}'
 $list=child $h SysListView32
 "list items=$(rows $list)"
 [void][Rx]::SetForegroundWindow($h)
 Start-Sleep -Milliseconds 250
 function pressQA($control,$x,$y){
  $pos=bounds $control
  $t=$p.MainWindowTitle
  for($attempt=0;$attempt -lt 3;$attempt++){
  [Windows.Forms.Cursor]::Position=[drawing.point]::new(($pos.L+$x),($pos.T+$y))
  Start-Sleep -Milliseconds 220
  $at=($y -shl 16)+$x
  [void][Pop2]::PostMessageW($control,0x201,[intptr]1,$at)
  Start-Sleep -Milliseconds 905
  "before release $([Pop2]::GetDlgItem($list,0x6174))"
  [void][Pop2]::PostMessageW($control,0x202,[intptr]0,$at)
  Start-Sleep -Milliseconds 580
  $p.Refresh()
  if($p.MainWindowTitle -ne $t){break}
  "Retrying simulated mouse press, pointer=$([Windows.Forms.Cursor]::Position)"
  }
 }
 function widthsQA{
  $p.Refresh()
  "$($p.MainWindowTitle) widths=$((0..3|%{[Pop2]::SendMessageW($list,0x101D,$_,0)}) -join ',')"
 }
 $bar=child $h RxChrome
 "chrome=$bar"
 function panelQA(){[Pop2]::GetDlgItem($list,0x6174)}
 function goQA($win,$x,$y){
  $a=bounds $win
  [Windows.Forms.Cursor]::Position=[drawing.point]::new(($a.L+$x),($a.T+$y))
  start-sleep -milliseconds 145
  clickQA $win $x $y
  start-sleep -milliseconds 400
 }
 function barQA($x,$y){$rect=bounds $bar;goQA $bar ($x-($rect.L-23)) ($y-($rect.T-20))}
 function typeQA($win,$str){
  foreach($letter in $str.ToCharArray()){[void][Pop2]::PostMessageW($win,0x102,[intptr][int]$letter,1)}
  start-sleep -milliseconds 310
 }
 function infoQA($name){widthsQA;shotArchive $h $name}
 function getPanel(){
  for($a=0;$a -lt 4;$a++){
    $out=panelQA
    if($out.ToInt64()){return $out}
    goQA $list 48 36
  }
  return (panelQA)
 }
 function nameMode($suffix,$quick){
  widthsQA
  if(!$p.MainWindowTitle.EndsWith($suffix) -or (([Pop2]::SendMessageW($list,0x101D,1,0).ToInt64() -eq 0) -ne $quick)){throw "Mode failed $suffix"}
 }


 if($p.MainWindowTitle -ne $root){throw $p.MainWindowTitle}


 if((rows $list) -ne 1){throw 'wrong folder'}
 [void][Rx]::SendMessage($h,0x8004,30,0)
 Start-Sleep -Milliseconds 1150
 $right=child $h RustExplorer
 if(!$right.ToInt64()){throw 'no split'}
 $rl=child $right SysListView32
 addrQA $right $fixture
 start-sleep -milliseconds 720
 if((rows $rl) -ne 1 -or (Get-FileHash -LiteralPath $dest).Hash -ne $oldHash){throw 'wrong target'}
 [void][Rx]::SendMessage($h,0x8364,0,0)

 function branchQA($l){[Pop2]::GetDlgItem($l,0x6174)}
 function snapQA($w,$n){
 if(!$w.ToInt64() -or ![QA]::IsChild($h,$w)){throw "lost $n"}
 shotArchive $w $n
 (Get-FileHash "$base\$n.png").Hash
 }
 goQA $list 48 36
 $lq=branchQA $list
 goQA $lq 48 34
 start-sleep -milliseconds 650
 goQA $rl 45 36
 $rq=branchQA $rl
 goQA $rq 48 34
 if($Merge){start-sleep -milliseconds 420;goQA $rq 208 34}
 start-sleep -milliseconds 700
 [Windows.Forms.Cursor]::Position=[drawing.point]::new(90,77)
 start-sleep -milliseconds 320
 shotArchive $h rivaMergedBefore
 $left0=snapQA $lq leftBegin
 $right0=snapQA $rq rightBegin
 $watch=[diagnostics.stopwatch]::StartNew()
 Add-Type 'using System;using System.Runtime.InteropServices;public class ModCheck{[DllImport("user32.dll")] public static extern short GetAsyncKeyState(int k);}'
 foreach($k in 16,17,18){if([ModCheck]::GetAsyncKeyState($k) -lt 0){throw "modifier active"}}

 function manifestQA($dir){
  @(Get-ChildItem -LiteralPath $dir -Force -Recurse -ErrorAction Stop | ForEach-Object {
   $rel=$_.FullName.Substring($dir.Length+1)
   if($_.PSIsContainer){"D:$rel"}else{"F:$rel"}
  } | Sort-Object) -join '|'
 }

 function inventoryQA($dir){
  @(Get-ChildItem -LiteralPath $dir -Recurse -Force -ErrorAction Stop|ForEach-Object {
   $rel=$_.FullName.Substring($dir.Length+1)
   if($_.PSIsContainer){"D:$rel"}else{"F:$rel $((Get-FileHash -LiteralPath $_.FullName).Hash)"}
  }|Sort-Object) -join '|'
 }
 $originalLeft=inventoryQA $root
 $originalRight=inventoryQA $fixture
 $sourceBefore=manifestQA $root
 $destBefore=manifestQA $fixture
 dragQA $lq $rq 36
 if($Merge){
  for($i=0;$i -lt 65;$i++){
   $panel=child $right AvalonCopyConflict
   if($panel.ToInt64()){break}
   Start-Sleep -Milliseconds 95
  }
  if(!$panel.ToInt64()){shotArchive $h mergeMissingQA;throw 'missing merge prompt'}
  start-sleep -milliseconds 220
  shotArchive $h mergePromptQA
  $b=bounds $panel

  clickQA $panel ([int](($b.R-$b.L)*2.5/4)) ($b.B-$b.T-17)
  'selected Merge'
  start-sleep -milliseconds 900
  $dialog=child $right AvalonCopyConflict
  if(!$dialog.ToInt64()){throw 'overwrite prompt missing'}
  shotArchive $h rivaOverwrite
  if((Get-FileHash -LiteralPath $dest).Hash -ne $oldHash){throw 'premature replace'}

  $button=@{Skip=0;KeepBoth=1;Replace=2;Cancel=3}[$Decision]
  $b=bounds $dialog
  clickQA $dialog ([int](($b.R-$b.L)*($button+0.5)/4)) ($b.B-$b.T-17)
  "selected $Decision"
 }
 [Windows.Forms.Cursor]::Position=[drawing.point]::new(90,77)
 $watch.Restart()
 do{
  start-sleep -milliseconds 220
  $busy=(child $right AvalonCopyConflict).ToInt64() -or (child $right RxProgress).ToInt64()
  if($watch.Elapsed.TotalSeconds -gt 18){shotArchive $h timeoutQA;throw 'operation pending'}
 }until(!$busy -and $watch.Elapsed.TotalMilliseconds -gt 2000)
 start-sleep -milliseconds 600
 shotArchive $h rivaMergedResult
 if((branchQA $list) -ne $lq -or (branchQA $rl) -ne $rq){throw 'lost Quick Nav overlay'}
 $sameLeft=(snapQA $lq leftFinish) -eq $left0
 $sameRight=(snapQA $rq rightFinish) -eq $right0
 function checkPathQA($name,$columns){
  $before=[Drawing.Bitmap]::new("$base\${name}Begin.png")
  $after=[Drawing.Bitmap]::new("$base\${name}Finish.png")
  try{
   if($before.Size -ne $after.Size){throw "changed dimensions $name"}
   # The last column can change contents. Compare its heading and all ancestor selections.
   # Account for the viewport shrinking earlier columns beside the preferred active column.
   $active=[Math]::Min(165,$before.Width-102)
   $ancestors=[Math]::Min($columns-1,[Math]::Floor(($before.Width-$active)/102))
   $width=if($ancestors){$ancestors*[Math]::Min(165,[Math]::Floor(($before.Width-$active)/$ancestors))}else{0}
   for($y=0;$y -lt $before.Height;$y++){
    if($y -lt 21){$limit=$before.Width}else{$limit=$width}
    for($x=0;$x -lt $limit;$x++){
     if($before.GetPixel($x,$y) -ne $after.GetPixel($x,$y)){throw "branch changed $name $x $y"}
    }
   }
  }finally{$before.Dispose();$after.Dispose()}
 }
 checkPathQA left 2
 checkPathQA right 3
 "same branches and handles; entire overlays unchanged left=$sameLeft right=$sameRight"
 $cancel=$false
 $skip=$Decision -eq 'Skip'
 $copy=$false
 $target="$dst\Bundle"
 $expect=if($Decision -eq 'Replace'){$hash}else{$oldHash}
 if((Get-FileHash -LiteralPath $dest).Hash -ne $expect){throw 'wrong conflict contents'}
 if([io.file]::ReadAllText("$target\Keep.txt") -ne 'original'){throw 'lost unrelated file'}
 $extra=@(gci -LiteralPath $target -Force -File|? Name -notin 'Keep.txt','Move-proof.txt')
 if($extra.Count -ne [int]($Decision -eq 'KeepBoth')){throw 'extra file count'}
 if($extra.Count){
  if((Get-FileHash -LiteralPath $extra[0].FullName).Hash -ne $hash){throw 'duplicate mismatch'}
  "duplicate verified $($extra[0].Name)"
 }
 function treeQA($dir){
  if([io.file]::ReadAllText("$dir\Nested\Child.txt") -ne 'nested proof' -or ![io.directory]::Exists("$dir\Nested\Empty")){throw 'tree mismatch'}
 }

 $sourceTree=manifestQA $root
 $destTree=manifestQA $fixture
 "source after=$sourceTree"
 "destination after=$destTree"
 if($copy -or $cancel){
  if($sourceTree -ne $sourceBefore){throw 'source tree changed'}
 }elseif($skip){
  if($sourceTree -ne 'D:Projects|D:Projects\Season 11|D:Projects\Season 11\Bundle|F:Projects\Season 11\Bundle\Move-proof.txt'){throw 'wrong skip remainder'}
 }elseif($sourceTree -ne 'D:Projects|D:Projects\Season 11'){throw 'unexpected source entries'}
 if($cancel -and $destTree -ne $destBefore){throw 'cancel changed tree'}
 if($copy -or $cancel -or $skip){
  if((Get-FileHash -LiteralPath $file).Hash -ne $hash){throw 'lost source'}
  if($copy -or $cancel){treeQA $src}
  if(!$sameLeft){throw 'source column changed'}
 }elseif((Test-Path -LiteralPath $src) -or $sameLeft){throw 'source move failed'}
 if($cancel){
  if(@(gci -LiteralPath $target -Force).Count -ne 2 -or !$sameRight){throw 'cancel modified destination'}
 }else{
  treeQA $target
  if($sameRight){throw 'destination stale'}
 }
 "PASS $Operation $Decision"

 [void][Rx]::SendMessage($right,0x8364,0,0)
 start-sleep -milliseconds 300
 $focused=focusQA
 if($focused -ne $rl -and $focused -ne $rq){throw "unexpected focus $focused rightList=$rl rightNav=$rq"}
 "Ctrl+Z in receiving pane $focused"
 keyQA $focused '^z'
 start-sleep -milliseconds 3400
 shotArchive $h moveUndoQA
 if((branchQA $list) -ne $lq -or (branchQA $rl) -ne $rq){throw 'pane lost on undo'}
 $leftUndo=snapQA $lq leftUndo
 $rightUndo=snapQA $rq rightUndo
 "overlay matches after undo left=$($leftUndo -eq $left0) right=$($rightUndo -eq $right0)"
 $restoredLeft=inventoryQA $root
 $restoredRight=inventoryQA $fixture
 "files and paths restored source=$($restoredLeft -eq $originalLeft) destination=$($restoredRight -eq $originalRight)"
 if($originalLeft -ne $restoredLeft -or $originalRight -ne $restoredRight){throw "undo mismatch $restoredLeft $restoredRight"}
 if($leftUndo -ne $left0 -or $rightUndo -ne $right0){throw 'view mismatch'}
 "PASS undo $Decision"
}finally{
 if($changed -and [QA]::GetClipboardSequenceNumber() -eq $changed){if($saved){[Windows.Forms.Clipboard]::SetText($saved)}else{[Windows.Forms.Clipboard]::Clear()}}
 [Windows.Forms.Cursor]::Position=$cursor
 if($p -and !$p.HasExited){[void]$p.CloseMainWindow();[void]$p.WaitForExit(1650)}
}
