# Windows PowerShell 5.1 with the Microsoft Huihui Desktop voice.
# Create an optional, local test-only fixture without opening an audio device.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Speech
$folder = Join-Path $PSScriptRoot '../build/m76-synthetic'
New-Item -ItemType Directory -Force -Path $folder | Out-Null
$pcm = New-Object System.IO.MemoryStream
$voice = New-Object System.Speech.Synthesis.SpeechSynthesizer
try {
    $voice.SelectVoice('Microsoft Huihui Desktop')
    $format = New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(
        48000, [System.Speech.AudioFormat.AudioBitsPerSample]::Sixteen,
        [System.Speech.AudioFormat.AudioChannel]::Mono)
    $voice.SetOutputToAudioStream($pcm, $format)
    # Use code points to make the generated sentence independent of the shell code page.
    $phrase = [char[]]@(0x4eca,0x5929,0x4e0b,0x5348,0x4e09,0x70b9,0xff0c,0x6211,
                        0x4eec,0x4e00,0x8d77,0x53bb,0x56fe,0x4e66,0x9986,0x770b,0x4e66,0x3002)
    $voice.Speak(($phrase -join ''))
    [System.IO.File]::WriteAllBytes((Join-Path $folder 'generated.pcm'), $pcm.ToArray())
} finally {
    $voice.Dispose()
    $pcm.Dispose()
}
