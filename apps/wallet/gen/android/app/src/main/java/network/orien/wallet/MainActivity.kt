package network.orien.wallet

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.os.Bundle
import android.view.View
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat

class MainActivity : TauriActivity() {
  // The camera cutout (or the status bar strip), in CSS pixels: top, right,
  // bottom, left. Many web views report no safe area for a cutout, so the
  // page asks for these instead (window.OrienAndroid.insets()).
  @Volatile private var safe = "0,0,0,0"
  private var web: WebView? = null

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    Bio.activity = this
    val content = findViewById<View>(android.R.id.content)
    ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
      // Keep inputs above the keyboard. Forward cutout insets to the WebView
      // so the wallet's safe-area CSS protects controls over a full-bleed background.
      val ime = WindowInsetsCompat.Type.ime()
      view.setPadding(0, 0, 0, insets.getInsets(ime).bottom)
      // The top keeps clear of the (hidden) status bar's strip as well:
      // many phones put their camera there without declaring a cutout.
      val edges = insets.getInsets(WindowInsetsCompat.Type.displayCutout())
      val bar = insets.getInsetsIgnoringVisibility(WindowInsetsCompat.Type.statusBars())
      val density = resources.displayMetrics.density
      safe = listOf(maxOf(edges.top, bar.top), edges.right, edges.bottom, edges.left).joinToString(",") { (it / density).toString() }
      web?.post { web?.evaluateJavascript("window.orienInsets && window.orienInsets()", null) }
      WindowInsetsCompat.Builder(insets)
        .setInsets(ime, androidx.core.graphics.Insets.NONE)
        .build()
    }
    hideSystemBars()
    ViewCompat.requestApplyInsets(content)
  }

  override fun onWebViewCreate(webView: WebView) {
    web = webView
    webView.addJavascriptInterface(object {
      @JavascriptInterface fun insets(): String = safe
      @JavascriptInterface fun isPlayBuild(): Boolean = BuildConfig.PLAY_BUILD
      // Android's web view refuses the page's own clipboard, so Copy and
      // Paste go through the app's.
      @JavascriptInterface fun copy(text: String): Boolean = try {
        val clip = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
        clip.setPrimaryClip(ClipData.newPlainText("Orien", text))
        true
      } catch (e: Exception) { false }
      @JavascriptInterface fun paste(): String = try {
        val clip = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
        clip.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(this@MainActivity)?.toString() ?: ""
      } catch (e: Exception) { "" }
    }, "OrienAndroid")
  }

  override fun onWindowFocusChanged(hasFocus: Boolean) {
    super.onWindowFocusChanged(hasFocus)
    if (hasFocus) hideSystemBars()
  }

  private fun hideSystemBars() {
    val controller = WindowCompat.getInsetsController(window, window.decorView)
    controller.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
    controller.hide(WindowInsetsCompat.Type.systemBars())
  }
}
