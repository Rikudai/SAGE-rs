[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$OutputEncoding = [System.Text.Encoding]::UTF8

$result = [ordered]@{
    is_playing = $false
    track      = ""
    title      = ""
    artist     = ""
    album      = ""
    app        = ""
    status     = "Stopped"
    spoken     = "Nenhuma mídia parece estar tocando no momento."
}

function Format-AppName([string]$AppId) {
    if ([string]::IsNullOrWhiteSpace($AppId)) { return "" }
    if ($AppId -match 'Spotify') { return "Spotify" }
    if ($AppId -match 'Chrome') { return "Google Chrome" }
    if ($AppId -match 'msedge|Edge') { return "Microsoft Edge" }
    if ($AppId -match 'Firefox') { return "Firefox" }
    if ($AppId -match 'VLC') { return "VLC" }
    return $AppId
}

# 1. Consultar API WinRT GSMTC (Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager)
try {
    Add-Type -AssemblyName System.Runtime.WindowsRuntime -ErrorAction Stop

    $asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
        $_.Name -eq 'AsTask' -and
        $_.GetParameters().Count -eq 1 -and
        $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
    })[0]

    function Await-WinRT($WinRtTask, [Type]$ResultType) {
        $asTask = $asTaskGeneric.MakeGenericMethod($ResultType)
        $netTask = $asTask.Invoke($null, @($WinRtTask))
        $netTask.Wait(5000) | Out-Null
        return $netTask.Result
    }

    $sessionManagerType = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager, Windows.Media, ContentType = WindowsRuntime]
    $mediaPropsType = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionMediaProperties, Windows.Media, ContentType = WindowsRuntime]

    $manager = Await-WinRT ($sessionManagerType::RequestAsync()) $sessionManagerType
    if ($manager) {
        $selectedSession = $null
        $currentSession = $manager.GetCurrentSession()

        if ($currentSession) {
            $currentInfo = $currentSession.GetPlaybackInfo()
            if ($currentInfo -and $currentInfo.PlaybackStatus.ToString() -eq "Playing") {
                $selectedSession = $currentSession
            }
        }

        if (-not $selectedSession) {
            $sessions = $manager.GetSessions()
            if ($sessions) {
                foreach ($s in $sessions) {
                    $info = $s.GetPlaybackInfo()
                    if ($info -and $info.PlaybackStatus.ToString() -eq "Playing") {
                        $selectedSession = $s
                        break
                    }
                }
                if (-not $selectedSession) {
                    $selectedSession = if ($currentSession) { $currentSession } else { $sessions | Select-Object -First 1 }
                }
            } else {
                $selectedSession = $currentSession
            }
        }

        if ($selectedSession) {
            $playbackInfo = $selectedSession.GetPlaybackInfo()
            $status = if ($playbackInfo -and $null -ne $playbackInfo.PlaybackStatus) {
                $playbackInfo.PlaybackStatus.ToString()
            } else {
                "Unknown"
            }

            $props = Await-WinRT ($selectedSession.TryGetMediaPropertiesAsync()) $mediaPropsType
            if ($props -and ($props.Title -or $props.Artist)) {
                $appId = $selectedSession.SourceAppUserModelId
                $cleanApp = Format-AppName $appId
                $isPlaying = ($status -eq "Playing")
                $title = if ($props.Title) { [string]$props.Title } else { "" }
                $artist = if ($props.Artist) { [string]$props.Artist } else { "" }
                $album = if ($props.AlbumTitle) { [string]$props.AlbumTitle } else { "" }

                $result.is_playing = $isPlaying
                $result.track      = $title
                $result.title      = $title
                $result.artist     = $artist
                $result.album      = $album
                $result.app        = $cleanApp
                $result.status     = $status

                if ($isPlaying) {
                    if ($artist) {
                        $result.spoken = "Está tocando '$title' de $artist no $cleanApp."
                    } else {
                        $result.spoken = "Está tocando '$title' no $cleanApp."
                    }
                } else {
                    if ($artist) {
                        $result.spoken = "A reprodução de '$title' de $artist está com status $status no $cleanApp."
                    } else {
                        $result.spoken = "A reprodução de '$title' está com status $status no $cleanApp."
                    }
                }

                $result | ConvertTo-Json -Compress
                exit 0
            }
        }
    }
} catch {
    # Caso GSMTC falhe ou não esteja disponível, prossegue para os fallbacks
}

# 2. Fallback: Janela principal do Spotify
try {
    $spotifyProcs = Get-Process -Name "Spotify" -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowTitle }
    foreach ($proc in $spotifyProcs) {
        $wTitle = $proc.MainWindowTitle.Trim()
        if ($wTitle -and $wTitle -notin @("Spotify", "Spotify Free", "Spotify Premium")) {
            $parts = $wTitle -split " - ", 2
            $artist = ""
            $track = $wTitle
            if ($parts.Length -eq 2) {
                $artist = $parts[0].Trim()
                $track = $parts[1].Trim()
            }
            $result.is_playing = $true
            $result.track      = $track
            $result.title      = $track
            $result.artist     = $artist
            $result.app        = "Spotify"
            $result.status     = "Playing"
            $result.spoken     = if ($artist) {
                "Está tocando '$track' de $artist no Spotify."
            } else {
                "Está tocando '$track' no Spotify."
            }
            $result | ConvertTo-Json -Compress
            exit 0
        }
    }
} catch {
}

$result | ConvertTo-Json -Compress
exit 0
