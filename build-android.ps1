$ErrorActionPreference = 'Stop'
$src = $PSScriptRoot
$outApk = Join-Path $src '天堂-JMComic3-RS-v2.1.12-android-arm64.apk'
$keystore = Join-Path $src 'android-signing.jks'
$stage = Join-Path $env:LOCALAPPDATA 'jmcomic3-rs-android-build'

$env:ANDROID_HOME = 'C:\Android\Sdk'
$env:NDK_HOME = 'C:\Android\Sdk\ndk\28.2.13676358'
$env:JAVA_HOME = 'C:\Program Files\Java\jdk-17'
$env:PATH = "$env:JAVA_HOME\bin;$env:ANDROID_HOME\platform-tools;$env:ANDROID_HOME\build-tools\35.0.0;$env:PATH"
$env:HTTPS_PROXY = 'http://127.0.0.1:7877'
$env:HTTP_PROXY = 'http://127.0.0.1:7877'
Remove-Item Env:GRADLE_OPTS -ErrorAction SilentlyContinue

New-Item -ItemType Directory -Force $stage | Out-Null

# Sync pure-ASCII staging workspace (preserving incremental target/, gen/, node_modules/)
Copy-Item (Join-Path $src 'Cargo.toml') $stage -Force
if (Test-Path (Join-Path $src 'Cargo.lock')) {
    Copy-Item (Join-Path $src 'Cargo.lock') $stage -Force
}
Copy-Item (Join-Path $src 'package.json') $stage -Force

robocopy (Join-Path $src 'crates') (Join-Path $stage 'crates') /MIR /XD target /NFL /NDL /NJH /NJS | Out-Null
robocopy (Join-Path $src 'ui') (Join-Path $stage 'ui') /MIR /NFL /NDL /NJH /NJS | Out-Null
robocopy (Join-Path $src 'src-tauri') (Join-Path $stage 'src-tauri') /MIR /XD target gen /NFL /NDL /NJH /NJS | Out-Null
if (Test-Path (Join-Path $src 'node_modules')) {
    if (-not (Test-Path (Join-Path $stage 'node_modules\@tauri-apps\cli'))) {
        robocopy (Join-Path $src 'node_modules') (Join-Path $stage 'node_modules') /E /NFL /NDL /NJH /NJS | Out-Null
    }
}

Push-Location $stage
try {
    if (-not (Test-Path (Join-Path $stage 'node_modules\@tauri-apps\cli'))) {
        npm install --registry=https://registry.npmmirror.com --no-audit --no-fund
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }
    if (-not (Test-Path (Join-Path $stage 'src-tauri\gen\android'))) {
        npx tauri android init --ci --skip-targets-install
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }

    $androidDir = Join-Path $stage 'src-tauri\gen\android'
    $utf8NoBom = New-Object System.Text.UTF8Encoding $false

    # Replace generated Android mipmap icons with original jmcomic3-mod white circular cat icon
    $refIcons = Join-Path $src 'reference\jmcomic3-mod\icons'
    $resRoot = Join-Path $androidDir 'app\src\main\res'
    if (Test-Path $refIcons) {
        foreach ($d in @('mipmap-mdpi','mipmap-hdpi','mipmap-xhdpi','mipmap-xxhdpi','mipmap-xxxhdpi')) {
            $dir = Join-Path $resRoot $d
            if (Test-Path $dir) {
                Copy-Item "$refIcons\o-.png" (Join-Path $dir 'ic_launcher.png') -Force
                Copy-Item "$refIcons\Gc.png" (Join-Path $dir 'ic_launcher_round.png') -Force
                Copy-Item "$refIcons\as.png" (Join-Path $dir 'ic_launcher_foreground.png') -Force
            }
        }
    }

    # Patch app/build.gradle.kts: match installed Android 36 SDK and enable cleartext for http://jmimg.localhost
    $appGradle = Join-Path $androidDir 'app\build.gradle.kts'
    if (Test-Path $appGradle) {
        $ag = Get-Content -Raw $appGradle
        $ag = $ag -replace 'compileSdk = 37', 'compileSdk = 36'
        $ag = $ag -replace 'targetSdk = 37', 'targetSdk = 36'
        $ag = $ag -replace 'manifestPlaceholders\["usesCleartextTraffic"\] = "false"', 'manifestPlaceholders["usesCleartextTraffic"] = "true"'
        [System.IO.File]::WriteAllText($appGradle, $ag, $utf8NoBom)
    }

    # Remove any duplicate usesCleartextTraffic attribute if AndroidManifest already uses placeholder
    $manifest = Join-Path $androidDir 'app\src\main\AndroidManifest.xml'
    if (Test-Path $manifest) {
        $xml = Get-Content -Raw $manifest
        if (($xml | Select-String -Pattern 'usesCleartextTraffic' -AllMatches).Matches.Count -gt 1) {
            $xml = $xml -replace ' android:usesCleartextTraffic="true"', ''
            [System.IO.File]::WriteAllText($manifest, $xml, $utf8NoBom)
        }
    }

    # Add Aliyun Maven mirrors to build.gradle.kts, buildSrc/build.gradle.kts, and buildSrc/settings.gradle.kts
    $mirrorRepos = @'
        maven { url = uri("https://maven.aliyun.com/repository/google") }
        maven { url = uri("https://maven.aliyun.com/repository/public") }
        maven { url = uri("https://maven.aliyun.com/repository/gradle-plugin") }
        google()
        mavenCentral()
'@
    foreach ($gf in @((Join-Path $androidDir 'build.gradle.kts'), (Join-Path $androidDir 'buildSrc\build.gradle.kts'))) {
        if (Test-Path $gf) {
            $txt = Get-Content -Raw $gf
            if ($txt -notmatch 'maven\.aliyun\.com') {
                $txt = $txt -replace "google\(\)\r?\n\s*mavenCentral\(\)", $mirrorRepos.Trim()
                [System.IO.File]::WriteAllText($gf, $txt, $utf8NoBom)
            }
        }
    }
    $bsSettings = Join-Path $androidDir 'buildSrc\settings.gradle.kts'
    $bsSettingsContent = @'
pluginManagement {
    repositories {
        maven { url = uri("https://maven.aliyun.com/repository/gradle-plugin") }
        maven { url = uri("https://maven.aliyun.com/repository/public") }
        maven { url = uri("https://maven.aliyun.com/repository/google") }
        gradlePluginPortal()
        google()
        mavenCentral()
    }
}
'@
    [System.IO.File]::WriteAllText($bsSettings, $bsSettingsContent, $utf8NoBom)

    # Use local gradle-9.9.2-bin.zip if already cached, else fast Tencent mirror
    $wProps = Join-Path $androidDir 'gradle\wrapper\gradle-wrapper.properties'
    $localZip = Join-Path $stage 'gradle-9.9.2-bin.zip'
    if (Test-Path $wProps) {
        if (Test-Path $localZip) {
            $uri = "file:///" + ($localZip -replace '\\','/')
            $wp = "distributionBase=GRADLE_USER_HOME`ndistributionUrl=$uri`ndistributionPath=wrapper/dists`nzipStorePath=wrapper/dists`nzipStoreBase=GRADLE_USER_HOME`n"
        } else {
            $wp = (Get-Content -Raw $wProps) -replace 'https\\://services\.gradle\.org/distributions/', 'https\://mirrors.cloud.tencent.com/gradle/'
        }
        [System.IO.File]::WriteAllText($wProps, $wp, $utf8NoBom)
    }

    # Configure proxy + nonProxyHosts for Aliyun/Tencent in gradle.properties
    $gProps = Join-Path $androidDir 'gradle.properties'
    if (Test-Path $gProps) {
        $gp = Get-Content -Raw $gProps
        if ($gp -notmatch 'systemProp\.http\.nonProxyHosts') {
            $gp = ($gp -replace 'systemProp\.(http|https)\.proxy.*\r?\n?', '').TrimEnd()
            $gp += "`nsystemProp.http.proxyHost=127.0.0.1`nsystemProp.http.proxyPort=7877`nsystemProp.https.proxyHost=127.0.0.1`nsystemProp.https.proxyPort=7877`nsystemProp.http.nonProxyHosts=maven.aliyun.com|mirrors.cloud.tencent.com|localhost|127.0.0.1`n"
            [System.IO.File]::WriteAllText($gProps, $gp, $utf8NoBom)
        }
    }

    npx tauri android build --apk --target aarch64
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    $apk = Get-ChildItem -Recurse (Join-Path $androidDir 'app\build\outputs\apk') -Filter '*.apk' |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (-not $apk) { throw 'APK output not found' }

    # Generate signing keystore if missing
    if (-not (Test-Path $keystore)) {
        & "$env:JAVA_HOME\bin\keytool.exe" -genkeypair -v -keystore $keystore -alias jmcomic3rs `
            -keyalg RSA -keysize 2048 -validity 10000 `
            -storepass jmcomic3rs -keypass jmcomic3rs `
            -dname "CN=Tiantang, OU=Dev, O=JMComic3RS, L=Local, S=Local, C=CN"
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }

    $aligned = Join-Path $stage 'jmcomic3-rs-aligned.apk'
    Remove-Item $aligned -ErrorAction SilentlyContinue
    & "$env:ANDROID_HOME\build-tools\35.0.0\zipalign.exe" -f -p 4 $apk.FullName $aligned
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    & "$env:ANDROID_HOME\build-tools\35.0.0\apksigner.bat" sign `
        --ks $keystore --ks-key-alias jmcomic3rs `
        --ks-pass pass:jmcomic3rs --key-pass pass:jmcomic3rs `
        --out $outApk $aligned
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    Remove-Item $aligned -ErrorAction SilentlyContinue

    & "$env:ANDROID_HOME\build-tools\35.0.0\apksigner.bat" verify --print-certs $outApk
    $item = Get-Item $outApk
    Write-Host ("Android APK build succeeded: {0} ({1:N2} MB)" -f $item.FullName, ($item.Length / 1MB))
} finally {
    Pop-Location
}
