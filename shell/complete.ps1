# Rift completion server for PowerShell (crates/rift-core/src/shell_complete.rs).
#
# Run as `powershell -Command <this>`, so the user's profile (and the argument
# completers it registers) is read first. Answers requests read from stdin: an
# id, a directory, the command line, the index n of the word being completed,
# then n+1 words, one per line (not used here). The line is data: PowerShell's
# own TabExpansion2 completes it, as on Tab; nothing is evaluated. The reply on
# stdout is
#   \x1e begin <id>
#   \x1f<word>\x1f<description>      (one per match)
#   \x1e end <id>
# No double quote in this file: it travels as one command-line argument.

$in = New-Object System.IO.StreamReader ([Console]::OpenStandardInput()), (New-Object System.Text.UTF8Encoding $false)
$out = New-Object System.IO.StreamWriter ([Console]::OpenStandardOutput()), (New-Object System.Text.UTF8Encoding $false)
$out.NewLine = [string][char]10
$out.AutoFlush = $true
$rs = [string][char]30
$us = [string][char]31
# the first completion loads modules: before the requests are timed
try { $null = TabExpansion2 -inputScript 'Get-Ch' -cursorColumn 6 } catch {}
$out.WriteLine($rs + 'ready')
while ($true) {
    $id = $in.ReadLine()
    $cwd = $in.ReadLine()
    $line = $in.ReadLine()
    $n = $in.ReadLine()
    if ($null -eq $n -or $n -notmatch '^[0-9]+$') { break }
    for ($i = 0; $i -le [int]$n; $i++) { $null = $in.ReadLine() }
    $out.WriteLine($rs + 'begin ' + $id)
    try {
        Set-Location -LiteralPath $cwd -ErrorAction Stop
        $found = TabExpansion2 -inputScript $line -cursorColumn $line.Length
        $found.CompletionMatches | Select-Object -First 200 | ForEach-Object {
            $word = $_.CompletionText
            # Rift quotes the word itself
            if ($word.Length -ge 2 -and $word[0] -eq [char]39 -and $word[-1] -eq [char]39) {
                $word = $word.Substring(1, $word.Length - 2).Replace([string][char]39 + [char]39, [string][char]39)
            }
            $tip = if ([string]$_.ToolTip -ne $word) { ([string]$_.ToolTip -split '[\r\n]')[0] } else { '' }
            if ($tip.Length -gt 120) { $tip = $tip.Substring(0, 120) }
            $out.WriteLine($us + $word + $us + $tip)
        }
    } catch {}
    $out.WriteLine($rs + 'end ' + $id)
}
