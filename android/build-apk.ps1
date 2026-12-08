# Builds the Android browser into dist\AeronixBrowser.apk. Needs the Android SDK (platform,
# build tools, NDK), a JDK and the Rust Android targets. No Gradle.
#
#   .\android\build-apk.ps1            signed with a throwaway test key
#   .\android\build-apk.ps1 -Release   signed with your own key (makes it the first time, asks for its password)
param([switch]$Release)

$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$sdk = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { "$env:LOCALAPPDATA\Android\Sdk" }
$jar = "$sdk\platforms\android-37.0\android.jar"
$tools = "$sdk\build-tools\37.0.0"
$clang = "$sdk\ndk\30.0.16248370\toolchains\llvm\prebuilt\windows-x86_64\bin"
$jdk = if ($env:JAVA_HOME) { $env:JAVA_HOME } else { (Get-ChildItem "$env:ProgramFiles\Java" -Directory -Filter 'jdk*' | Sort-Object Name | Select-Object -Last 1).FullName }
$env:Path = "$env:USERPROFILE\.cargo\bin;$jdk\bin;" + $env:Path
$env:JAVA_HOME = $jdk
if (-not ((Test-Path "$tools\aapt2.exe") -and (Test-Path $jar))) {
    throw "The Android SDK (platform 37, build tools 37.0.0) was not found in $sdk. Set ANDROID_HOME to its folder."
}
$key = "$env:USERPROFILE\AeronixKeys\aeronix-android.jks"
if ($Release -and -not (Test-Path $key)) {
    Write-Host "`nMaking your Android signing key (once only)." -ForegroundColor Cyan
    Write-Host "Choose a password of at least 6 characters. What you type stays hidden."
    Write-Host "Write it down and keep a copy of $key somewhere safe:"
    Write-Host "without both, you can never publish an update of the app.`n"
    New-Item -ItemType Directory -Force (Split-Path $key) | Out-Null
    keytool -genkeypair -keystore $key -alias aeronix -keyalg RSA -keysize 4096 -validity 10000 -dname "CN=Aeronix Browser"
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path $key)) { throw "No key was made. Run this again." }
    Write-Host "`nKey made. Building the app; it asks for the password once more to sign it.`n" -ForegroundColor Cyan
}

function Invoke-Tool {
    param([string]$what, [scriptblock]$command)
    & $command
    if ($LASTEXITCODE -ne 0) { throw "$what failed" }
}

$build = "$here\build"
if (Test-Path $build) { Remove-Item -Recurse -Force $build }
New-Item -ItemType Directory -Force "$build\gen", "$build\classes", "$build\dex", "$build\apk\lib", "$here\..\dist" | Out-Null

# The safety rules, for 64 bit phones, older 32 bit phones and the emulator.
$targets = @(
    @{ Rust = 'aarch64-linux-android'; Abi = 'arm64-v8a'; Clang = 'aarch64-linux-android29' },
    @{ Rust = 'armv7-linux-androideabi'; Abi = 'armeabi-v7a'; Clang = 'armv7a-linux-androideabi29' },
    @{ Rust = 'x86_64-linux-android'; Abi = 'x86_64'; Clang = 'x86_64-linux-android29' }
)
Push-Location "$here\native"
try {
    foreach ($t in $targets) {
        $name = 'CARGO_TARGET_' + $t.Rust.ToUpper().Replace('-', '_') + '_LINKER'
        Set-Item "env:$name" "$clang\$($t.Clang)-clang.cmd"
        Invoke-Tool "Rust build for $($t.Abi)" { cmd /c "cargo build --release --locked --target $($t.Rust) 2>&1" }
        New-Item -ItemType Directory -Force "$build\apk\lib\$($t.Abi)" | Out-Null
        Copy-Item "$here\native\target\$($t.Rust)\release\libaeronix.so" "$build\apk\lib\$($t.Abi)\"
    }
} finally { Pop-Location }

# The icon is the same logo the Windows programs use.
$res = "$build\res"
Copy-Item -Recurse "$here\app\res" $res
New-Item -ItemType Directory -Force "$res\drawable-nodpi" | Out-Null
Copy-Item "$here\..\assets\logo.png" "$res\drawable-nodpi\logo.png"

Copy-Item -Recurse "$here\app\assets" "$build\assets"
Copy-Item "$here\..\assets\logo.png" "$build\assets\logo.png"
# The new tab page is the Windows browser's own. Keep these out of sub folders: aapt2 on Windows
# stores a sub folder with a backslash, and the app then cannot open the file.
foreach ($f in 'newtab.html', 'widgets.js', 'widgets.css', 'common.css') { Copy-Item "$here\..\crates\aeronix-browser\ui\$f" "$build\assets\" }
# So are the protections that run inside pages: copied out of its source, so there is one version.
foreach ($s in @{ File = 'shields.rs'; Name = 'CONTENT_JS'; Out = 'shields.js' }, @{ File = 'guard.rs'; Name = 'PAGE_JS'; Out = 'guard.js' }) {
    $code = [IO.File]::ReadAllText("$here\..\crates\aeronix-browser\src\$($s.File)")
    $found = [regex]::Match($code, "const $($s.Name): &str = r#`"(.*?)`"#;", 'Singleline')
    if (-not $found.Success) { throw "$($s.Name) was not found in $($s.File)" }
    [IO.File]::WriteAllText("$build\assets\$($s.Out)", $found.Groups[1].Value)
}

Invoke-Tool 'Resources' { & "$tools\aapt2.exe" compile --dir $res -o "$build\res.zip" }
Invoke-Tool 'Packaging' {
    & "$tools\aapt2.exe" link -o "$build\unsigned.apk" -I $jar --manifest "$here\app\AndroidManifest.xml" -A "$build\assets" `
        --java "$build\gen" --min-sdk-version 29 --target-sdk-version 36 --version-code 3 --version-name 1.5.0 "$build\res.zip"
}
$sources = @(Get-ChildItem "$here\app\java", "$build\gen" -Recurse -Filter *.java | ForEach-Object FullName)
Invoke-Tool 'Java' { javac -nowarn --release 17 -classpath $jar -d "$build\classes" $sources }
$classes = @(Get-ChildItem "$build\classes" -Recurse -Filter *.class | ForEach-Object FullName)
Invoke-Tool 'Dex' { & "$tools\d8.bat" --release --min-api 29 --lib $jar --output "$build\dex" $classes }

Copy-Item "$build\dex\classes.dex" "$build\apk\"
Invoke-Tool 'Adding code' { jar --update --file "$build\unsigned.apk" -C "$build\apk" classes.dex -C "$build\apk" lib }
Invoke-Tool 'Alignment' { & "$tools\zipalign.exe" -f 4 "$build\unsigned.apk" "$build\aligned.apk" }

$out = "$here\..\dist\AeronixBrowser.apk"
if ($Release) {
    Invoke-Tool 'Signing' { & "$tools\apksigner.bat" sign --ks $key --out $out "$build\aligned.apk" }
} else {
    # Android's well known test key and password: fine for trying the app, never for sharing it.
    $test = "$here\test.keystore"
    if (-not (Test-Path $test)) {
        Invoke-Tool 'Test key' { cmd /c "keytool -genkeypair -keystore `"$test`" -storepass android -keypass android -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 10000 -dname `"CN=Android Debug`" 2>&1" }
    }
    $out = "$here\..\dist\AeronixBrowser-test.apk"
    Invoke-Tool 'Signing' { & "$tools\apksigner.bat" sign --ks $test --ks-pass pass:android --out $out "$build\aligned.apk" }
}
Remove-Item "$out.idsig" -ErrorAction SilentlyContinue
Invoke-Tool 'Checking the signature' { & "$tools\apksigner.bat" verify $out }
"Built {0} ({1:N1} MB)" -f (Resolve-Path $out), ((Get-Item $out).Length / 1MB)
