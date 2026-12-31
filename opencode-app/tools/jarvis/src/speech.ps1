param(
  [Parameter(Mandatory = $true)]
  [ValidateSet('voices', 'recognizers', 'devices', 'tts', 'stt', 'record', 'play-wav', 'play-media')]
  [string]$Mode
)

# Run by tools/jarvis/src/audio.mjs. Reads a JSON payload from stdin, writes one JSON line to stdout.
# Uses Windows PowerShell 5.1 (powershell.exe) because System.Speech lives in .NET Framework.
$ErrorActionPreference = 'Stop'

function Emit($value) {
  $value | ConvertTo-Json -Compress -Depth 6
}

$raw = [Console]::In.ReadToEnd()
$req = @{}
if ($raw -and $raw.Trim().Length -gt 0) {
  $parsed = $raw | ConvertFrom-Json
  foreach ($prop in $parsed.PSObject.Properties) { $req[$prop.Name] = $prop.Value }
}

function Get-Opt([string]$name, $default) {
  if ($req.ContainsKey($name) -and $null -ne $req[$name] -and "$($req[$name])" -ne '') { return $req[$name] }
  return $default
}

$micSource = @'
using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public static class JarvisMic
{
    [StructLayout(LayoutKind.Sequential)]
    private struct WAVEFORMATEX
    {
        public ushort wFormatTag;
        public ushort nChannels;
        public uint nSamplesPerSec;
        public uint nAvgBytesPerSec;
        public ushort nBlockAlign;
        public ushort wBitsPerSample;
        public ushort cbSize;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct WAVEHDR
    {
        public IntPtr lpData;
        public uint dwBufferLength;
        public uint dwBytesRecorded;
        public IntPtr dwUser;
        public uint dwFlags;
        public uint dwLoops;
        public IntPtr lpNext;
        public IntPtr reserved;
    }

    [DllImport("winmm.dll")]
    private static extern int waveInOpen(out IntPtr hwi, uint uDeviceID, ref WAVEFORMATEX lpFormat, IntPtr dwCallback, IntPtr dwInstance, uint fdwOpen);
    [DllImport("winmm.dll")]
    private static extern int waveInPrepareHeader(IntPtr hwi, IntPtr pwh, uint cbwh);
    [DllImport("winmm.dll")]
    private static extern int waveInUnprepareHeader(IntPtr hwi, IntPtr pwh, uint cbwh);
    [DllImport("winmm.dll")]
    private static extern int waveInAddBuffer(IntPtr hwi, IntPtr pwh, uint cbwh);
    [DllImport("winmm.dll")]
    private static extern int waveInStart(IntPtr hwi);
    [DllImport("winmm.dll")]
    private static extern int waveInStop(IntPtr hwi);
    [DllImport("winmm.dll")]
    private static extern int waveInReset(IntPtr hwi);
    [DllImport("winmm.dll")]
    private static extern int waveInClose(IntPtr hwi);

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct WAVEINCAPS
    {
        public ushort wMid;
        public ushort wPid;
        public uint vDriverVersion;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)]
        public string szPname;
        public uint dwFormats;
        public ushort wChannels;
        public ushort wReserved1;
    }

    [DllImport("winmm.dll")]
    private static extern uint waveInGetNumDevs();
    [DllImport("winmm.dll", CharSet = CharSet.Unicode)]
    private static extern int waveInGetDevCapsW(UIntPtr uDeviceID, out WAVEINCAPS pwic, uint cbwic);

    public static string[] ListDevices()
    {
        uint count = waveInGetNumDevs();
        string[] names = new string[count];
        for (uint i = 0; i < count; i++)
        {
            WAVEINCAPS caps;
            int rc = waveInGetDevCapsW((UIntPtr)i, out caps, (uint)Marshal.SizeOf(typeof(WAVEINCAPS)));
            names[i] = rc == 0 ? caps.szPname : ("Device " + i);
        }
        return names;
    }

    public static void Record(string path, int milliseconds, int sampleRate, int deviceIndex)
    {
        if (milliseconds < 200) milliseconds = 200;
        WAVEFORMATEX fmt = new WAVEFORMATEX();
        fmt.wFormatTag = 1;
        fmt.nChannels = 1;
        fmt.nSamplesPerSec = (uint)sampleRate;
        fmt.wBitsPerSample = 16;
        fmt.nBlockAlign = 2;
        fmt.nAvgBytesPerSec = (uint)(sampleRate * 2);

        uint deviceId = deviceIndex < 0 ? 0xFFFFFFFFu : (uint)deviceIndex;
        IntPtr hwi;
        int rc = waveInOpen(out hwi, deviceId, ref fmt, IntPtr.Zero, IntPtr.Zero, 0);
        if (rc != 0) throw new InvalidOperationException("No microphone input device (waveInOpen error " + rc + ").");

        int maxBytes = (sampleRate * 2 * milliseconds) / 1000;
        byte[] buffer = new byte[maxBytes + (sampleRate * 2)];
        IntPtr headerPtr = Marshal.AllocHGlobal(Marshal.SizeOf(typeof(WAVEHDR)));
        GCHandle pin = GCHandle.Alloc(buffer, GCHandleType.Pinned);
        try
        {
            WAVEHDR hdr = new WAVEHDR();
            hdr.lpData = pin.AddrOfPinnedObject();
            hdr.dwBufferLength = (uint)buffer.Length;
            Marshal.StructureToPtr(hdr, headerPtr, false);
            int size = Marshal.SizeOf(typeof(WAVEHDR));
            rc = waveInPrepareHeader(hwi, headerPtr, (uint)size);
            if (rc != 0) throw new InvalidOperationException("waveInPrepareHeader failed: " + rc);
            rc = waveInAddBuffer(hwi, headerPtr, (uint)size);
            if (rc != 0) throw new InvalidOperationException("waveInAddBuffer failed: " + rc);
            rc = waveInStart(hwi);
            if (rc != 0) throw new InvalidOperationException("waveInStart failed: " + rc);
            Thread.Sleep(milliseconds + 150);
            waveInStop(hwi);
            waveInReset(hwi);
            WAVEHDR done = (WAVEHDR)Marshal.PtrToStructure(headerPtr, typeof(WAVEHDR));
            waveInUnprepareHeader(hwi, headerPtr, (uint)size);
            int recorded = (int)done.dwBytesRecorded;
            if (recorded <= 0) recorded = maxBytes;
            if (recorded > buffer.Length) recorded = buffer.Length;

            using (FileStream fs = File.Create(path))
            using (BinaryWriter w = new BinaryWriter(fs))
            {
                w.Write(Encoding.ASCII.GetBytes("RIFF"));
                w.Write(36 + recorded);
                w.Write(Encoding.ASCII.GetBytes("WAVE"));
                w.Write(Encoding.ASCII.GetBytes("fmt "));
                w.Write(16);
                w.Write((short)1);
                w.Write((short)1);
                w.Write(sampleRate);
                w.Write(sampleRate * 2);
                w.Write((short)2);
                w.Write((short)16);
                w.Write(Encoding.ASCII.GetBytes("data"));
                w.Write(recorded);
                w.Write(buffer, 0, recorded);
            }
        }
        finally
        {
            pin.Free();
            Marshal.FreeHGlobal(headerPtr);
            waveInClose(hwi);
        }
    }
}
'@

try {
  switch ($Mode) {
    'voices' {
      Add-Type -AssemblyName System.Speech
      $synth = New-Object System.Speech.Synthesis.SpeechSynthesizer
      try {
        $voices = @($synth.GetInstalledVoices() | ForEach-Object {
          [pscustomobject]@{
            name = $_.VoiceInfo.Name
            culture = $_.VoiceInfo.Culture.Name
            gender = "$($_.VoiceInfo.Gender)"
            enabled = $_.Enabled
          }
        })
        Emit @{ ok = $true; voices = $voices }
      } finally { $synth.Dispose() }
    }
    'recognizers' {
      Add-Type -AssemblyName System.Speech
      $items = @([System.Speech.Recognition.SpeechRecognitionEngine]::InstalledRecognizers() | ForEach-Object {
        [pscustomobject]@{ id = $_.Id; culture = $_.Culture.Name; name = $_.Name }
      })
      Emit @{ ok = $true; recognizers = $items }
    }
    'tts' {
      Add-Type -AssemblyName System.Speech
      $text = [string](Get-Opt 'text' '')
      if (-not $text) { throw 'No text to speak.' }
      $synth = New-Object System.Speech.Synthesis.SpeechSynthesizer
      try {
        $voice = [string](Get-Opt 'voice' '')
        if ($voice) { $synth.SelectVoice($voice) }
        $rate = [int](Get-Opt 'rate' 0)
        if ($rate -ne 0) { $synth.Rate = [Math]::Max(-10, [Math]::Min(10, $rate)) }
        $outFile = [string](Get-Opt 'outFile' '')
        if ($outFile) {
          $synth.SetOutputToWaveFile($outFile)
          $synth.Speak($text)
          Emit @{ ok = $true; outFile = $outFile }
        } else {
          $synth.SetOutputToDefaultAudioDevice()
          $synth.Speak($text)
          Emit @{ ok = $true; spoke = $text.Length }
        }
      } finally { $synth.Dispose() }
    }
    'stt' {
      Add-Type -AssemblyName System.Speech
      $cultureName = [string](Get-Opt 'culture' 'en-US')
      $wavPath = [string](Get-Opt 'wavPath' '')
      $timeoutMs = [int](Get-Opt 'timeoutMs' 10000)
      $engine = $null
      try { $engine = New-Object System.Speech.Recognition.SpeechRecognitionEngine([System.Globalization.CultureInfo]::new($cultureName)) }
      catch { $engine = New-Object System.Speech.Recognition.SpeechRecognitionEngine }
      try {
        $engine.LoadGrammar((New-Object System.Speech.Recognition.DictationGrammar))
        $result = $null
        if ($wavPath) {
          if (-not (Test-Path -LiteralPath $wavPath)) { throw "WAV file not found: $wavPath" }
          $engine.SetInputToWaveFile($wavPath)
          $result = $engine.Recognize()
        } else {
          $engine.SetInputToDefaultAudioDevice()
          $result = $engine.Recognize([TimeSpan]::FromMilliseconds($timeoutMs))
        }
        if ($null -eq $result) {
          Emit @{ ok = $true; text = ''; confidence = 0; empty = $true }
        } else {
          Emit @{ ok = $true; text = $result.Text; confidence = [Math]::Round([double]$result.Confidence, 4); empty = $false }
        }
      } finally { if ($engine) { $engine.Dispose() } }
    }
    'devices' {
      Add-Type -TypeDefinition $micSource -Language CSharp
      $names = @([JarvisMic]::ListDevices())
      $devices = @()
      for ($i = 0; $i -lt $names.Length; $i++) {
        $devices += [pscustomobject]@{ index = $i; name = $names[$i] }
      }
      Emit @{ ok = $true; devices = $devices }
    }
    'record' {
      $outFile = [string](Get-Opt 'outFile' '')
      if (-not $outFile) { throw 'No outFile for recording.' }
      $seconds = [double](Get-Opt 'seconds' 5)
      $sampleRate = [int](Get-Opt 'sampleRate' 16000)
      $device = [int](Get-Opt 'device' -1)
      Add-Type -TypeDefinition $micSource -Language CSharp
      [JarvisMic]::Record($outFile, [int]($seconds * 1000), $sampleRate, $device)
      Emit @{ ok = $true; outFile = $outFile; seconds = $seconds; sampleRate = $sampleRate; device = $device }
    }
    'play-wav' {
      $file = [string](Get-Opt 'file' '')
      if (-not (Test-Path -LiteralPath $file)) { throw "WAV file not found: $file" }
      $player = New-Object System.Media.SoundPlayer($file)
      $player.PlaySync()
      Emit @{ ok = $true; file = $file }
    }
    'play-media' {
      $file = [string](Get-Opt 'file' '')
      if (-not (Test-Path -LiteralPath $file)) { throw "Media file not found: $file" }
      $maxMs = [int](Get-Opt 'timeoutMs' 60000)
      Add-Type -AssemblyName PresentationCore
      $player = New-Object System.Windows.Media.MediaPlayer
      $player.Open([Uri]$file)
      $player.Play()
      $start = Get-Date
      $opened = $false
      while (((Get-Date) - $start).TotalMilliseconds -lt $maxMs) {
        Start-Sleep -Milliseconds 120
        if ($player.NaturalDuration.HasTimeSpan) {
          $opened = $true
          if ($player.Position -ge $player.NaturalDuration.TimeSpan) { break }
        }
      }
      $player.Stop()
      $player.Close()
      Emit @{ ok = $opened; played = $opened; file = $file }
    }
    default { throw "Unknown mode: $Mode" }
  }
}
catch {
  Emit @{ ok = $false; error = $_.Exception.Message }
  exit 1
}
