# Windows.Media.Ocr sidecar for `pdfxi create ocr --engine windows`.
#
# Reads one PNG/JPEG with the built-in OCR engine and prints a JSON object in
# the same shape the CLI's `--words` file uses: top-left pixel boxes. The WinRT
# API does not expose per-word confidence, so every word reports 100 and the
# output documents that. Exit 3 when no OCR engine or language pack exists.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Image,
    [string]$Language = ''
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
    $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and
    $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
})[0]
function Await($WinRtTask, $ResultType) {
    $asTask = $asTaskGeneric.MakeGenericMethod($ResultType)
    $netTask = $asTask.Invoke($null, @($WinRtTask))
    $netTask.Wait(-1) | Out-Null
    $netTask.Result
}

[Windows.Storage.StorageFile, Windows.Storage, ContentType = WindowsRuntime] | Out-Null
[Windows.Graphics.Imaging.BitmapDecoder, Windows.Graphics.Imaging, ContentType = WindowsRuntime] | Out-Null
[Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType = WindowsRuntime] | Out-Null
[Windows.Globalization.Language, Windows.Globalization, ContentType = WindowsRuntime] | Out-Null

$path = (Resolve-Path -LiteralPath $Image).Path
$file = Await ([Windows.Storage.StorageFile]::GetFileFromPathAsync($path)) ([Windows.Storage.StorageFile])
$stream = Await ($file.OpenAsync([Windows.Storage.FileAccessMode]::Read)) ([Windows.Storage.Streams.IRandomAccessStream])
$decoder = Await ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($stream)) ([Windows.Graphics.Imaging.BitmapDecoder])
$bitmap = Await ($decoder.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])

if ($Language) {
    $languageObject = [Windows.Globalization.Language]::new($Language)
    $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage($languageObject)
} else {
    $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages()
}
if ($null -eq $engine) {
    [Console]::Error.WriteLine("no Windows OCR engine for language '$Language'")
    exit 3
}

$result = Await ($engine.RecognizeAsync($bitmap)) ([Windows.Media.Ocr.OcrResult])
$words = New-Object System.Collections.Generic.List[object]
foreach ($line in $result.Lines) {
    foreach ($word in $line.Words) {
        # The engine can return raw control characters (U+0000-U+001F, U+007F)
        # inside recognized text. A raw control character is invalid JSON when
        # the document is serialized, so replace it with a space, trim, and
        # drop words that carry nothing but controls.
        $text = ([string]$word.Text) -replace '[\u0000-\u001F\u007F]', ' '
        $text = $text.Trim()
        if (-not $text) { continue }
        $rect = $word.BoundingRect
        $words.Add([ordered]@{
            text       = $text
            x          = [double]$rect.X
            y          = [double]$rect.Y
            width      = [double]$rect.Width
            height     = [double]$rect.Height
            confidence = 100.0
        })
    }
}
$document = [ordered]@{
    language = $engine.RecognizerLanguage.LanguageTag
    words    = $words
}
$json = $document | ConvertTo-Json -Depth 4 -Compress
# Write UTF-8 without a BOM directly to the standard output stream: the host
# console encoding must not decide what the reader parses.
$bytes = [System.Text.UTF8Encoding]::new($false).GetBytes($json + "`n")
$stdout = [Console]::OpenStandardOutput()
$stdout.Write($bytes, 0, $bytes.Length)
$stdout.Flush()
