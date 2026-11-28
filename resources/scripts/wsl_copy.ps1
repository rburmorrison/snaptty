$ErrorActionPreference = 'Stop'

Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing

$base64 = (@($input) -join '').Trim()
if ([string]::IsNullOrEmpty($base64)) {
    throw 'No Base64 PNG payload received on stdin'
}

$bytes = [Convert]::FromBase64String($base64)
$pngStream = New-Object System.IO.MemoryStream (,$bytes)
$bitmapStream = New-Object System.IO.MemoryStream (,$bytes)
$bitmap = $null

try {
    $bitmap = [System.Drawing.Image]::FromStream($bitmapStream)
    $data = New-Object System.Windows.Forms.DataObject
    $data.SetData('PNG', $false, $pngStream)
    $data.SetImage($bitmap)
    [System.Windows.Forms.Clipboard]::SetDataObject($data, $true, 5, 50)
} finally {
    if ($null -ne $bitmap) {
        $bitmap.Dispose()
    }
    $bitmapStream.Dispose()
    $pngStream.Dispose()
}
