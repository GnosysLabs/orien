#!/usr/bin/env bash
# Check the final, minified APK. R8 can remove methods only called from Rust.
set -euo pipefail
export LC_ALL=C
apk=${1:?Pass the signed release APK}
dexdump -l plain "$apk" | awk -F "'" '
  /Class descriptor +:/ { owner = $2; method = ""; signature = "" }
  /Superclass +:/ && owner == "Lnetwork/orien/wallet/MainActivity;" {
    inherits = ($2 == "Lnetwork/orien/wallet/TauriActivity;")
  }
  owner == "Lnetwork/orien/wallet/TauriActivity;" {
    if ($0 ~ /name +:/) { method = $2; signature = "" }
    if ($0 ~ /type +:/) signature = $2
    if ($0 ~ /access +:.*PUBLIC/ && $0 !~ /STATIC|ABSTRACT/ &&
        method == "getPluginManager" && signature == "()Lapp/tauri/plugin/PluginManager;") found = 1
  }
  END {
    if (!inherits || !found) {
      print "Missing Android startup bridge: MainActivity must inherit TauriActivity.getPluginManager()" > "/dev/stderr"
      exit 1
    }
    print "Android startup bridge verified in DEX"
  }
'
