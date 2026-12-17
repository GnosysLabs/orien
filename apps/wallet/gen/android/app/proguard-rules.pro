# Add project specific ProGuard rules here.
# You can control the set of applied configuration files using the
# proguardFiles setting in build.gradle.
#
# For more details, see
#   http://developer.android.com/guide/developing/tools/proguard.html

# If your project uses WebView with JS, uncomment the following
# and specify the fully qualified class name to the JavaScript interface
# class:
#-keepclassmembers class fqcn.of.javascript.interface.for.webview {
#   public *;
#}

# Uncomment this to preserve the line number information for
# debugging stack traces.
#-keepattributes SourceFile,LineNumberTable

# If you keep the line number information, uncomment this to
# hide the original source file name.
#-renamesourcefileattribute SourceFile

# Tauri calls this inherited method by name over JNI at launch. A cached
# Rust build can skip generating app/proguard-tauri.pro in a new checkout.
-keep class network.orien.wallet.TauriActivity {
  public app.tauri.plugin.PluginManager getPluginManager();
}

# Orien: Rust calls Bio over JNI, so keep it whole and by name.
-keep class network.orien.wallet.Bio { *; }
-keep class network.orien.wallet.Updates { *; }
-keep class network.orien.wallet.Power { *; }
-keep class network.orien.wallet.Mine { *; }
-keep class network.orien.wallet.Push { *; }
# The page calls window.OrienAndroid (MainActivity's insets).
-keepclassmembers class * {
  @android.webkit.JavascriptInterface <methods>;
}
