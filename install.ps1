# Installs Gitfleet from a release, after checking what it downloaded against its checksum.

# Pasted into a terminal, it leaves no functions, variables, or settings there.
& {
    $ErrorActionPreference = 'Stop'

    # Windows PowerShell draws a progress bar that takes longer than the download itself.
    $ProgressPreference = 'SilentlyContinue'

    $programs = 'gf.exe', 'gitfleet.exe'
    $cargoWay = "You can build it with Cargo instead:`ncargo install --locked --git https://github.com/airscripts/gitfleet gitfleet"

    function Show-Usage {
        @(
            'Usage: install.ps1'
            'Install Gitfleet from a release, or replace an installed one.'
            ''
            'Environment:'
            '  GITFLEET_VERSION       Another version than the latest, such as 0.2.0'
            '  GITFLEET_PREFIX        Where its bin folder is, instead of %LOCALAPPDATA%\Programs\Gitfleet'
            '  GITFLEET_RELEASE_BASE  Another address of the release files, https:// or file://'
        ) | Write-Output
    }

    function Stop-Install([string] $Message) {
        [Console]::Error.WriteLine("[ERROR] $Message")

        # Without a file it runs in the terminal of whoever pasted it, which an exit would close.
        if ($PSCommandPath) { exit 2 }

        throw 'Gitfleet was not installed.'
    }

    function Write-Install([string] $Message) {
        Write-Output "[INFO] $Message"
    }

    function Get-Processor {
        # An x64 PowerShell on an ARM computer sees an x64 processor everywhere but here.
        $machine = 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Environment'
        $names = @($env:PROCESSOR_ARCHITEW6432, $env:PROCESSOR_ARCHITECTURE)

        try {
            $names += (Get-ItemProperty -LiteralPath $machine).PROCESSOR_ARCHITECTURE
        } catch {
            # Without it, the variables have to be enough.
        }

        if ($names -contains 'ARM64') { return 'aarch64' }
        if ($names -contains 'AMD64') { return 'x86_64' }

        Stop-Install "Gitfleet has no build for this processor. It runs on x64 and ARM64. $cargoWay"
    }

    function Test-Version([string] $Version) {
        if ($Version -notmatch '^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?\z') {
            Stop-Install "'$Version' is no version of Gitfleet. Use one such as 0.2.0."
        }
    }

    function Get-ReleaseFile([string] $Name) {
        $file = Join-Path $folder $Name

        if ($base.StartsWith('file://')) {
            Copy-Item -LiteralPath ([Uri]"$base/$Name").LocalPath $file
        } else {
            Invoke-WebRequest -UseBasicParsing -TimeoutSec 300 "$base/$Name" -OutFile $file
        }
    }

    # A new Windows runs no scripts, and the commands for checksums and archives are scripts there. What
    # .NET has works everywhere.
    function Get-Checksum([string] $File) {
        $algorithm = [Security.Cryptography.SHA256]::Create()
        $stream = [IO.File]::OpenRead($File)

        try {
            return [BitConverter]::ToString($algorithm.ComputeHash($stream)) -replace '-', ''
        } finally {
            $stream.Dispose()
            $algorithm.Dispose()
        }
    }

    # Nobody loses another program that has the same name.
    function Test-Installed([string] $Program) {
        if (-not (Test-Path -LiteralPath $Program)) { return }

        $answer = try { [string](& $Program --version) } catch { '' }

        if ($answer -notmatch '^gitfleet [0-9]') {
            Stop-Install "$Program does not answer as Gitfleet. Remove it, or choose another GITFLEET_PREFIX."
        }
    }

    function Get-StagedPath([string] $Program) {
        Join-Path $bin ".$PID.new.$Program"
    }

    function Get-OldPath([string] $Program) {
        Join-Path $bin ".$PID.old.$Program"
    }

    function Test-Start([string] $Program) {
        $global:LASTEXITCODE = 0
        $problem = ''
        $answer = try { [string](& $Program --version) } catch { $problem = $_.Exception.GetBaseException().Message; '' }

        if ($LASTEXITCODE -eq 0 -and $answer -match '^gitfleet [0-9]') { return }

        # This is how Windows says that a library is missing.
        if ($LASTEXITCODE -eq -1073741515) {
            $problem = 'It needs the Microsoft Visual C++ Redistributable, which this system does not have.'
        } elseif (-not $problem) {
            $problem = "It ended with code $LASTEXITCODE."
        }

        Stop-Install "The downloaded Gitfleet $version does not start on this system, so nothing was installed. $problem`n$cargoWay"
    }

    # Windows does not overwrite a program that runs, but it lets it have another name. When one of the
    # two cannot be replaced, or somebody stops it in between, both stay as they were.
    function Install-Programs {
        $complete = $false
        $reason = ''

        try {
            foreach ($program in $programs) {
                $installed = Join-Path $bin $program

                if (Test-Path -LiteralPath $installed) {
                    Move-Item -LiteralPath $installed (Get-OldPath $program)
                }

                Move-Item -LiteralPath (Get-StagedPath $program) $installed
            }

            $complete = $true
        } catch {
            $reason = "$_"
        } finally {
            if (-not $complete) { Restore-Programs }
        }

        if ($complete) { return }

        $message = "Cannot write to $bin. Close every program that uses Gitfleet, then try again. $reason"

        foreach ($program in $kept.Keys) {
            $message += "`n$program could not be put back. $($kept[$program])"
        }

        Stop-Install $message
    }

    function Restore-Programs {
        foreach ($program in $programs) {
            $installed = Join-Path $bin $program
            $old = Get-OldPath $program

            try {
                if (Test-Path -LiteralPath $old) {
                    Move-Item -Force -LiteralPath $old $installed
                } elseif (-not (Test-Path -LiteralPath (Get-StagedPath $program))) {
                    Remove-Item -Force -LiteralPath $installed
                }
            } catch {
                $kept[$program] = if (Test-Path -LiteralPath $old) {
                    "The one from before is $old."
                } else {
                    "The new one is still $installed."
                }
            }
        }
    }

    # The old file of a program that is missing, or could not be put back, is all that is left of it.
    function Test-Leftover([string] $File) {
        if ($File -notmatch '^\.[0-9]+\.(new|old)\.((gitfleet|gf)\.exe)\z') { return $false }
        if ($Matches[1] -eq 'new') { return $true }

        return (Test-Path -LiteralPath (Join-Path $bin $Matches[2])) -and -not $kept.ContainsKey($Matches[2])
    }

    function Show-PathHint {
        if (($env:Path -split ';') -notcontains $bin) {
            Write-Install "Add this folder to Path under 'Edit environment variables for your account', then open a new terminal:"
            Write-Output $bin

            return
        }

        $found = Get-Command 'gitfleet.exe' -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1

        if ($found -and $found.Source -ne (Join-Path $bin 'gitfleet.exe')) {
            Write-Install "Your terminal still finds $($found.Source) first. Remove it to use the new one."
        }
    }

    if ($args.Count -eq 1 -and $args[0] -in '--help', '-h') {
        Show-Usage
        exit 0
    }

    if ($args.Count -gt 0) {
        Show-Usage
        exit 2
    }

    if ($env:OS -ne 'Windows_NT') {
        Stop-Install 'This installs Gitfleet on Windows. On Linux and macOS, use install.sh.'
    }

    $target = "$(Get-Processor)-pc-windows-msvc"
    $prefix = if ($env:GITFLEET_PREFIX) { $env:GITFLEET_PREFIX } else { Join-Path $env:LOCALAPPDATA 'Programs\Gitfleet' }

    # It goes into PATH, where a path that depends on the folder would find other programs.
    if ($prefix -notmatch '^([A-Za-z]:[\\/]|\\\\)') {
        Stop-Install "GITFLEET_PREFIX has to be a full path, and '$prefix' is not."
    }

    $bin = Join-Path $prefix 'bin'
    $releases = 'https://github.com/airscripts/gitfleet/releases'
    $version = "$env:GITFLEET_VERSION" -replace '^v', ''

    if ($version) { Test-Version $version }

    $base = if ($env:GITFLEET_RELEASE_BASE) {
        $env:GITFLEET_RELEASE_BASE.TrimEnd('/')
    } elseif ($version) {
        "$releases/download/v$version"
    } else {
        "$releases/latest/download"
    }

    if ($base -notmatch '^(https|file)://') {
        Stop-Install 'GITFLEET_RELEASE_BASE must begin with https:// or file://.'
    }

    foreach ($program in $programs) { Test-Installed (Join-Path $bin $program) }

    $folder = Join-Path ([IO.Path]::GetTempPath()) ([IO.Path]::GetRandomFileName())
    $created = -not (Test-Path -LiteralPath $bin)
    $kept = @{}
    New-Item -ItemType Directory -Path $folder | Out-Null

    try {
        try { Get-ReleaseFile 'SHA256SUMS' } catch {
            Stop-Install "Cannot download $base/SHA256SUMS. Check the connection, and the version if you chose one."
        }

        $checksums = @{}

        foreach ($line in Get-Content -LiteralPath (Join-Path $folder 'SHA256SUMS')) {
            $expected, $name = $line -split '  ', 2
            if ($name) { $checksums[$name] = $expected }
        }

        # The latest release says itself which version it is.
        if (-not $version) {
            $found = $checksums.Keys | Where-Object { $_ -match "^gitfleet-v(.+)-$target\.zip\z" } | Select-Object -First 1

            if (-not $found) { Stop-Install "This release has no Gitfleet for $target." }

            $version = $found -replace '^gitfleet-v', '' -replace "-$target\.zip\z", ''
            Test-Version $version
        }

        $package = "gitfleet-v$version-$target"
        $archive = "$package.zip"
        $expected = $checksums[$archive]

        if (-not $expected) { Stop-Install "This release has no $archive." }

        Write-Install "Downloading $archive."

        try { Get-ReleaseFile $archive } catch {
            Stop-Install "Cannot download $base/$archive, so nothing was installed. Try again."
        }

        $packed = Join-Path $folder $archive

        if ((Get-Checksum $packed) -ne $expected) {
            Stop-Install "$archive is not the file that was released, so nothing was installed. Try again."
        }

        Add-Type -AssemblyName System.IO.Compression.FileSystem

        try { [IO.Compression.ZipFile]::ExtractToDirectory($packed, $folder) } catch {
            Stop-Install "Cannot unpack $archive, so nothing was installed. Check the space on the disk, or set TEMP to another folder, then try again. $_"
        }

        # Both are complete in their folder before either gets its name, so a full disk leaves what was
        # there.
        try {
            New-Item -ItemType Directory -Force -Path $bin | Out-Null

            foreach ($program in $programs) {
                Copy-Item -LiteralPath (Join-Path (Join-Path $folder $package) $program) (Get-StagedPath $program)
            }
        } catch {
            Stop-Install "Cannot write to $bin. Check the space on the disk and who owns the folder, then try again. $_"
        }

        foreach ($program in $programs) { Test-Start (Get-StagedPath $program) }

        Install-Programs

        Write-Install "Installed Gitfleet $version in $bin."
        Show-PathHint
    } finally {
        Remove-Item -Recurse -Force -LiteralPath $folder

        # A program that still runs keeps its old file, and the next installation removes it.
        if (Test-Path -LiteralPath $bin) {
            Get-ChildItem -Force -LiteralPath $bin |
                Where-Object { Test-Leftover $_.Name } |
                Remove-Item -Force -ErrorAction SilentlyContinue

            if ($created -and -not (Get-ChildItem -Force -LiteralPath $bin)) {
                Remove-Item -Force -LiteralPath $bin
            }
        }
    }
} @args
