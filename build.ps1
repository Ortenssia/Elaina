<#
.SYNOPSIS
  Migration diagnostic for the retired Python workshop build entry.
  Mirrors build.py and redirects maintainers to elaina-rs/scripts/deploy-debug.ps1.
#>
param(
    [ValidateSet("workshop")]
    [string]$Target = "workshop"
)

[Console]::Error.WriteLine("The Python workshop build has been retired.")
[Console]::Error.WriteLine("Build and deploy the debug client in one step: elaina-rs/build_debug.bat")
[Console]::Error.WriteLine("(or pwsh -File elaina-rs/scripts/deploy-debug.ps1).")
[Console]::Error.WriteLine("Manual equivalent: npm --prefix elaina-rs/Web run build,")
[Console]::Error.WriteLine("then cargo build -p elaina-tauri (from elaina-rs),")
[Console]::Error.WriteLine("then deploy the verified debug executable to the repository Startup directory.")
exit 2
