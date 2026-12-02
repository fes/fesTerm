[CmdletBinding()]
param([Parameter(Mandatory)][string] $ResultPath)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
if ($env:OS -ne 'Windows_NT' -or $env:GITHUB_ACTIONS -ne 'true' -or
    $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or
    $env:FESTERM_REQUIRE_WINDOWS_FILES_VOLUMES -ne '1') {
    throw 'Volume fixtures require explicit disposable GitHub-hosted Windows admission.'
}
foreach ($name in @('FESTERM_WINDOWS_NTFS_FIXTURE', 'FESTERM_WINDOWS_REFS_FIXTURE')) {
    if (Test-Path ('Env:' + $name)) { throw 'Refuse pre-existing fixture environment context.' }
}
$principal = [Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Native volume qualification requires runner administrator privileges; this is not a skip.'
}
# New hosted images place RUNNER_TEMP on a ReFS Dev Drive. This fixture's
# ordinary-root control requires NTFS, so use the OS-owned system temp parent;
# only the fresh GUID child is ever changed, and its filesystem/capacity are
# still checked before any image is created.
$windows = [Environment]::GetFolderPath([Environment+SpecialFolder]::Windows)
if ([string]::IsNullOrWhiteSpace($windows)) { throw 'Windows system directory is unavailable.' }
$temp = [IO.Path]::GetFullPath((Join-Path $windows 'Temp')).TrimEnd([char]92)
if ($temp -notmatch '^[A-Za-z]:\\' -or $temp.Contains('"') -or $temp.Contains("`n") -or
    (Get-Item -LiteralPath $temp).Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) {
    throw 'Unexpected runner temporary parent.'
}
$root = Join-Path $temp ('festerm-volume-' + [Guid]::NewGuid().ToString('N'))
if (Test-Path -LiteralPath $root) { throw 'Fixture already exists.' }
$result = [IO.Path]::GetFullPath($ResultPath)
$stream = [IO.File]::Open($result, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::Read)
$writer = [IO.StreamWriter]::new($stream)
$writer.AutoFlush = $true
$deadline = [DateTime]::UtcNow.AddMinutes(8)
$images = @()
$failure = $null
$cleanupFailures = @()
$uncertainDiskPart = $false

function Record([string] $Stage, $Facts) {
    $writer.WriteLine((@{ stage = $Stage; facts = $Facts } | ConvertTo-Json -Compress -Depth 6))
}
function WorkBudget {
    if ([DateTime]::UtcNow -ge $deadline) { throw 'Volume fixture work deadline exhausted.' }
}
function ExactDisk($Entry) {
    $item = Get-Item -LiteralPath $Entry.path
    if ($item.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or
        $item.DirectoryName -ne $root -or $item.Length -gt 4GB) { throw 'Image custody changed.' }
    $image = Get-DiskImage -ImagePath $Entry.path
    $disk = @($image | Get-Disk)
    if (-not $image.Attached -or $image.ImagePath -ne $Entry.path -or $disk.Count -ne 1 -or
        $disk[0].IsBoot -or $disk[0].IsSystem -or $disk[0].Size -ne 4GB -or
        [string]::IsNullOrWhiteSpace($disk[0].UniqueId)) {
        throw 'Exact new image-to-disk association is unqualified.'
    }
    if ($Entry.uniqueId -and $disk[0].UniqueId -ne $Entry.uniqueId) { throw 'Held image disk changed.' }
    return $disk[0]
}
function DiskPart([string[]] $Lines, [string] $Name) {
    $path = Join-Path $root ($Name + '.diskpart')
    [IO.File]::WriteAllLines($path, $Lines, [Text.Encoding]::ASCII)
    $process = Start-Process -FilePath "$env:SystemRoot\System32\diskpart.exe" -ArgumentList @('/s', ('"' + $path + '"')) -PassThru -NoNewWindow
    if (-not $process.WaitForExit(60000)) {
        $script:uncertainDiskPart = $true
        # Only this script's owned interpreter; retain images on uncertain storage state.
        $process.Kill()
        throw 'Owned DiskPart timed out; no fixture cleanup qualification.'
    }
    if ($process.ExitCode -ne 0) { throw 'Owned image create/attach failed.' }
}

try {
    $selector = 'filesystem::tests::rooted_files_decline_native_refs_and_volume_mounts'
    $arguments = @('test', '--locked', '-p', 'festerm-tunnel-bridge', '--features', 'files-transfer', '--lib', $selector, '--', '--exact', '--ignored')
    $listing = @(& "$PSScriptRoot/run-windows-tests.ps1" -TimeoutSeconds 120 -CargoArguments ($arguments + @('--list')))
    if ($LASTEXITCODE -ne 0 -or @($listing | Where-Object { $_ -eq ($selector + ': test') }).Count -ne 1) { throw 'Native volume test must select exactly one case.' }
    WorkBudget
    [IO.Directory]::CreateDirectory($root) | Out-Null
    $acl = [Security.AccessControl.DirectorySecurity]::new()
    $sid = [Security.Principal.WindowsIdentity]::GetCurrent().User
    $acl.SetOwner($sid)
    $acl.SetAccessRuleProtection($true, $false)
    $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new(
        $sid, 'FullControl', 'ContainerInherit,ObjectInherit', 'None', 'Allow'))
    Set-Acl -LiteralPath $root -AclObject $acl
    $parentVolume = @(Get-Volume -FilePath $root)
    Record 'parent-volume-capacity' @{ count = $parentVolume.Count; volumes = @($parentVolume | ForEach-Object { @{ filesystem = [string]$_.FileSystemType; freeBytes = $_.SizeRemaining } }); requiredFreeBytes = 12GB }
    if ($parentVolume.Count -ne 1 -or $parentVolume[0].FileSystemType -ne 'NTFS' -or
        $parentVolume[0].SizeRemaining -lt 12GB) { throw 'Need NTFS parent and 12 GiB free for bounded images.' }
    $ntfsRoot = Join-Path $root 'allowed'
    $mounted = Join-Path $ntfsRoot 'mounted'
    [IO.Directory]::CreateDirectory($mounted) | Out-Null
    [IO.File]::WriteAllText((Join-Path $ntfsRoot 'public.md'), "ordinary NTFS control`n", [Text.UTF8Encoding]::new($false))
    $letter = @('Z', 'Y', 'X', 'W', 'V', 'U', 'T', 'S', 'R') | Where-Object {
        -not (Get-PSDrive -Name $_ -ErrorAction SilentlyContinue) -and
        -not ([Environment]::GetLogicalDrives() -contains ($_ + ':\')) -and
        -not (Get-Partition -DriveLetter $_ -ErrorAction SilentlyContinue)
    } | Select-Object -First 1
    if (-not $letter) { throw 'No unused letter for the new ReFS image.' }
    Record 'fresh-root-and-unused-letter' @{ root = $root; letter = $letter; parentFilesystem = 'NTFS' }
    foreach ($kind in @('NTFS', 'ReFS')) {
        WorkBudget
        $path = Join-Path $root ($kind + '.vhdx')
        if (Test-Path -LiteralPath $path) { throw 'Refuse existing image.' }
        $entry = @{ path = $path; uniqueId = $null; partition = $null; access = $null }
        $images += $entry # Cleanup must also account for partial create/attach.
        Record 'image-create-intent' @{ image = $path; maximumMiB = 4096 }
        # No physical-disk focus, partition or format command exists in DiskPart.
        DiskPart @("create vdisk file=`"$path`" maximum=4096 type=expandable", "select vdisk file=`"$path`"", 'attach vdisk', 'exit') $kind
        $disk = ExactDisk $entry
        if ($disk.PartitionStyle -ne 'RAW' -or $disk.NumberOfPartitions -ne 0) { throw 'New image is not empty RAW storage.' }
        $entry.uniqueId = $disk.UniqueId
        Record 'image-bound-before-initialize' @{ image = $path; disk = $disk.Number; uniqueId = $disk.UniqueId; bytes = $disk.Size }
        WorkBudget
        $disk | Initialize-Disk -PartitionStyle GPT | Out-Null
        $disk = ExactDisk $entry
        $partition = $disk | New-Partition -UseMaximumSize
        if ($partition.DiskNumber -ne $disk.Number) { throw 'Partition escaped owned image.' }
        $entry.partition = $partition.PartitionNumber
        Record 'partition-bound-before-format' @{ image = $path; disk = $disk.Number; partition = $entry.partition }
        WorkBudget
        $disk = ExactDisk $entry
        $partition = Get-Partition -DiskNumber $disk.Number -PartitionNumber $entry.partition
        $volume = @($partition | Format-Volume -FileSystem $kind -NewFileSystemLabel ('fes-' + $kind) -Force -Confirm:$false)
        if ($volume.Count -ne 1 -or $volume[0].FileSystemType -ne $kind) { throw 'Actual filesystem does not match requested case.' }
        if ($kind -eq 'NTFS') {
            if ((Get-Item -LiteralPath $mounted).Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or
                @(Get-ChildItem -LiteralPath $mounted -Force).Count -ne 0) { throw 'Mountpoint not new empty ordinary directory.' }
            $entry.access = $mounted + '\'
        } else {
            if (Get-PSDrive -Name $letter -ErrorAction SilentlyContinue) { throw 'Selected unused letter changed.' }
            if ([Environment]::GetLogicalDrives() -contains ($letter + ':\')) { throw 'Selected letter now exists.' }
            $entry.access = $letter + ':\'
        }
        $disk = ExactDisk $entry
        $partition = Get-Partition -DiskNumber $disk.Number -PartitionNumber $entry.partition
        $partition | Add-PartitionAccessPath -AccessPath $entry.access
        $current = Get-Partition -DiskNumber $disk.Number -PartitionNumber $entry.partition
        $actual = @($current | Get-Volume)
        if ($current.AccessPaths -notcontains $entry.access -or $actual.Count -ne 1 -or
            $actual[0].FileSystemType -ne $kind -or $actual[0].UniqueId -ne $volume[0].UniqueId -or
            $actual[0].UniqueId -eq $parentVolume[0].UniqueId) { throw 'Assigned partition/volume proof failed.' }
        if ($kind -eq 'NTFS') { $dataRoot = $mounted } else {
            $dataRoot = Join-Path $entry.access 'owned-root'
            [IO.Directory]::CreateDirectory($dataRoot) | Out-Null
        }
        [IO.File]::WriteAllText((Join-Path $dataRoot 'public.md'), "$kind volume control`n", [Text.UTF8Encoding]::new($false))
        if ([IO.File]::ReadAllText((Join-Path $dataRoot 'public.md')) -cne "$kind volume control`n") { throw 'Raw OS read control failed.' }
        Record 'volume-qualified' @{ image = $path; disk = $disk.Number; uniqueId = $disk.UniqueId; partition = $entry.partition; filesystem = $kind; volume = $actual[0].UniqueId; access = $entry.access; rawRead = $true }
    }
    $env:FESTERM_WINDOWS_NTFS_FIXTURE = $ntfsRoot
    $env:FESTERM_WINDOWS_REFS_FIXTURE = Join-Path ($letter + ':\') 'owned-root'
    WorkBudget
    & "$PSScriptRoot/run-windows-tests.ps1" -TimeoutSeconds 120 -CargoArguments ($arguments + @('--nocapture'))
    if ($LASTEXITCODE -ne 0) { throw 'Native production volume refusal test failed.' }
    Record 'native-test-pass' @{ selector = $selector }
} catch {
    $failure = $_
    Record 'first-failure' @{ message = $_.Exception.Message }
} finally {
    Remove-Item Env:FESTERM_WINDOWS_NTFS_FIXTURE, Env:FESTERM_WINDOWS_REFS_FIXTURE -ErrorAction SilentlyContinue
    foreach ($entry in $images) {
        try {
            if (-not (Test-Path -LiteralPath $entry.path)) { continue }
            if ($uncertainDiskPart) { throw 'Uncertain DiskPart state; retain fixture for runner disposal.' }
            $image = Get-DiskImage -ImagePath $entry.path
            if ($image.Attached) {
                $disk = ExactDisk $entry
                Record 'exact-image-detach-intent' @{ image = $entry.path; uniqueId = $disk.UniqueId }
                Dismount-DiskImage -ImagePath $entry.path
            }
            if ((Get-DiskImage -ImagePath $entry.path).Attached) { throw 'Exact image still attached.' }
            Record 'image-detached' @{ image = $entry.path }
        } catch { $cleanupFailures += $_.Exception.Message; Record 'cleanup-failure' @{ message = $_.Exception.Message } }
    }
    if ($cleanupFailures.Count -eq 0 -and (Test-Path -LiteralPath $root)) {
        # No recursive removal: remove only the exact owned mountpoint, canary,
        # empty parent, image files and DiskPart input files after all detaches.
        try {
            $allowed = Join-Path $root 'allowed'
            if (Test-Path -LiteralPath $allowed) {
                $mountEntry = @(Get-ChildItem -LiteralPath $allowed -Force | Where-Object Name -eq 'mounted')
                if ($mountEntry.Count -gt 1) { throw 'Ambiguous owned mountpoint.' }
                if ($mountEntry.Count -eq 1) {
                    [IO.Directory]::Delete((Join-Path $allowed 'mounted')) # No recursive traversal, including a dangling mount link.
                }
                [IO.File]::Delete((Join-Path $allowed 'public.md'))
                [IO.Directory]::Delete($allowed)
            }
            foreach ($entry in $images) {
                [IO.File]::Delete($entry.path)
                [IO.File]::Delete([IO.Path]::ChangeExtension($entry.path, '.diskpart'))
            }
            [IO.Directory]::Delete($root)
            Record 'owned-fixture-absent' @{ absent = -not (Test-Path -LiteralPath $root) }
        } catch { $cleanupFailures += $_.Exception.Message; Record 'cleanup-failure' @{ message = $_.Exception.Message } }
    }
    Record 'final' @{ passed = ($null -eq $failure -and $cleanupFailures.Count -eq 0); cleanupFailures = $cleanupFailures.Count }
    $writer.Dispose()
}
if ($failure) { throw $failure }
if ($cleanupFailures.Count -ne 0) { throw 'Native volume fixture cleanup failed.' }
