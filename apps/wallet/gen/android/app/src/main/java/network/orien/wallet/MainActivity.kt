package network.orien.wallet

import android.app.PictureInPictureParams
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.os.Build
import android.os.Bundle
import android.util.Rational
import android.view.View
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat

class MainActivity : TauriActivity() {
  companion object {
    private var current: MainActivity? = null

    /** From the small picture's return button: the video's page, where it got to. */
    fun watch(from: Context, id: String, at: Double) {
      from.startActivity(Intent(from, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP))
      current?.web?.evaluateJavascript("window.dispatchEvent(new CustomEvent('orien-video', { detail: { id: '$id', at: $at } }))", null)
    }
  }

  // The camera cutout (or the status bar strip), in CSS pixels: top, right,
  // bottom, left. Many web views report no safe area for a cutout, so the
  // page asks for these instead (window.OrienAndroid.insets()).
  @Volatile private var safe = "0,0,0,0"
  private var web: WebView? = null
  // An OrienTube video is playing: leaving the app shrinks it to the
  // phone's own picture in picture instead of stopping it.
  private var video = false
  // Its own small screen is opening over the wallet, which stays awake.
  private var popping = false

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    Bio.activity = this
    current = this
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
      @JavascriptInterface fun video(playing: Boolean) { runOnUiThread { watch(playing) } }
      @JavascriptInterface fun popVideo(url: String, id: String, at: Double) { runOnUiThread { pop(url, id, at) } }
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

  private val pictures by lazy {
    Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && packageManager.hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE)
  }

  private fun watch(playing: Boolean) {
    video = playing
    if (playing && Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) VideoActivity.close()
    // From Android 12 the system does it by itself, also for a swipe home.
    if (pictures && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) setPictureInPictureParams(shape())
  }

  /** A playing video's page is closing: the video goes on in a screen of its own. */
  private fun pop(url: String, id: String, at: Double) {
    watch(false)
    if (!pictures || Build.VERSION.SDK_INT < Build.VERSION_CODES.O || isInPictureInPictureMode || !VideoActivity.playable(url, id)) return
    popping = true
    startActivity(Intent(this, VideoActivity::class.java).putExtra("url", url).putExtra("id", id).putExtra("at", at)
      .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK or Intent.FLAG_ACTIVITY_NO_USER_ACTION or Intent.FLAG_ACTIVITY_NO_ANIMATION))
  }

  @androidx.annotation.RequiresApi(Build.VERSION_CODES.O)
  private fun shape(): PictureInPictureParams = PictureInPictureParams.Builder().setAspectRatio(Rational(16, 9)).apply {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) setAutoEnterEnabled(video)
  }.build()

  override fun onUserLeaveHint() {
    super.onUserLeaveHint()
    if (video && pictures && Build.VERSION.SDK_INT < Build.VERSION_CODES.S) {
      try { enterPictureInPictureMode(shape()) } catch (e: Exception) { }
    }
  }

  override fun onPause() {
    super.onPause()
    // Pausing the app pauses its page; in the small picture it plays on.
    if (popping || Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && isInPictureInPictureMode) web?.onResume()
  }

  override fun onResume() {
    super.onResume()
    popping = false
  }

  override fun onDestroy() {
    if (current === this) current = null
    super.onDestroy()
  }

  override fun onStop() {
    super.onStop()
    // The small picture was closed.
    web?.onPause()
  }

  override fun onPictureInPictureModeChanged(small: Boolean, config: Configuration) {
    super.onPictureInPictureModeChanged(small, config)
    if (small) web?.onResume()
    web?.evaluateJavascript("window.dispatchEvent(new CustomEvent('orien-pip', { detail: $small }))", null)
  }

  private fun hideSystemBars() {
    val controller = WindowCompat.getInsetsController(window, window.decorView)
    controller.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
    controller.hide(WindowInsetsCompat.Type.systemBars())
  }
}
