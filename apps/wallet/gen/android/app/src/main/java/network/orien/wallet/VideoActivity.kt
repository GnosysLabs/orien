package network.orien.wallet

import android.annotation.SuppressLint
import android.app.Activity
import android.app.PendingIntent
import android.app.PictureInPictureParams
import android.app.RemoteAction
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.res.Configuration
import android.graphics.Color
import android.graphics.drawable.Icon
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.util.Rational
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.annotation.RequiresApi
import androidx.core.content.ContextCompat
import org.json.JSONObject

/**
 * An OrienTube video on its own, in Android's picture in picture. Android
 * shrinks a whole screen, so a video that plays on while the wallet is in use
 * needs a screen to itself. It goes small as soon as it opens; its return
 * button hands the video back to its page in the wallet.
 */
@RequiresApi(Build.VERSION_CODES.O)
class VideoActivity : Activity() {
  companion object {
    private const val TOGGLE = "network.orien.wallet.VIDEO_TOGGLE"
    private const val VIDEO = "document.querySelector('bunny-stream-video')?.shadowRoot?.querySelector('video')"
    private var current: VideoActivity? = null
    private val ID = Regex("[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}")

    /** Only Bunny's own player, for the video it's said to be. */
    fun playable(url: String, id: String): Boolean {
      val uri = Uri.parse(url)
      return ID.matches(id) && uri.scheme == "https" && uri.host == "player.mediadelivery.net" && uri.userInfo == null &&
        uri.port == -1 && uri.pathSegments.size == 3 && uri.pathSegments[0] == "embed" && uri.pathSegments[2] == id
    }

    fun close() { current?.leave() }
  }

  private val main = Handler(Looper.getMainLooper())
  private var web: WebView? = null
  private var id = ""
  private var at = 0.0
  private var started = false
  private var playing = true
  private var asked = false
  private var small = false

  private val toggle = object : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
      web?.evaluateJavascript("{ const v = $VIDEO; if (v) v.paused ? void v.play().catch(() => {}) : v.pause(); }", null)
      main.removeCallbacks(watch)
      main.postDelayed(watch, 150)
    }
  }

  /** Where the video is, for the way back, and whether it plays, for the button. */
  private val watch = object : Runnable {
    override fun run() {
      web?.evaluateJavascript("(() => { const v = $VIDEO; return v && v.readyState > 1 ? { at: v.currentTime, paused: v.paused, ended: v.ended } : null; })()") { said ->
        val state = try { JSONObject(said) } catch (e: Exception) { null }
        if (state == null || isFinishing) return@evaluateJavascript
        if (!started) {
          // Only once it plays: Bunny first goes to where it last saw this video itself.
          started = !state.optBoolean("paused")
          web?.evaluateJavascript(if (started) "{ const v = $VIDEO; if (Math.abs(v.currentTime - $at) > 1) v.currentTime = $at; }" else "void $VIDEO.play().catch(() => {})", null)
          return@evaluateJavascript
        }
        if (state.optBoolean("ended")) { leave(); return@evaluateJavascript }
        at = state.optDouble("at", at)
        val now = !state.optBoolean("paused")
        if (now != playing) { playing = now; setPictureInPictureParams(shape()) }
      }
      main.postDelayed(this, if (started) 1000 else 200)
    }
  }

  @SuppressLint("SetJavaScriptEnabled")
  override fun onCreate(saved: Bundle?) {
    super.onCreate(saved)
    val url = intent.getStringExtra("url") ?: ""
    id = intent.getStringExtra("id") ?: ""
    at = intent.getDoubleExtra("at", 0.0).takeIf { it.isFinite() && it >= 0 } ?: 0.0
    // Brought back by the system after the app was closed: nothing to play.
    if (saved != null || !playable(url, id)) { leave(); return }
    current?.leave()
    current = this
    ContextCompat.registerReceiver(this, toggle, IntentFilter(TOGGLE), ContextCompat.RECEIVER_NOT_EXPORTED)
    asked = true
    web = WebView(this).apply {
      setBackgroundColor(Color.BLACK)
      settings.javaScriptEnabled = true
      settings.domStorageEnabled = true
      settings.allowFileAccess = false
      settings.allowContentAccess = false
      settings.mediaPlaybackRequiresUserGesture = false
      webViewClient = object : WebViewClient() {
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = true
        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean { leave(); return true }
      }
      // Bunny plays only for pages of ours.
      loadUrl(url, mapOf("Referer" to "https://orien.network/"))
    }
    setContentView(web)
    main.post(watch)
  }

  override fun onResume() {
    super.onResume()
    if (small || isFinishing) return
    small = true
    val shrunk = try { enterPictureInPictureMode(shape()) } catch (e: Exception) { false }
    // Switched off for Orien in Android's settings.
    if (!shrunk) leave()
  }

  private fun shape(): PictureInPictureParams {
    val name = if (playing) "Pause" else "Play"
    val tap = PendingIntent.getBroadcast(this, 0, Intent(TOGGLE).setPackage(packageName), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    val icon = Icon.createWithResource(this, if (playing) android.R.drawable.ic_media_pause else android.R.drawable.ic_media_play)
    return PictureInPictureParams.Builder().setAspectRatio(Rational(16, 9)).setActions(listOf(RemoteAction(icon, name, name, tap))).build()
  }

  // The return button makes this screen big again; closing the picture stops
  // it instead, sometimes only just after this is told.
  override fun onPictureInPictureModeChanged(now: Boolean, config: Configuration) {
    super.onPictureInPictureModeChanged(now, config)
    if (!now) main.postDelayed({ if (!isFinishing) { MainActivity.watch(this, id, at); leave() } }, 120)
  }

  override fun onStop() {
    super.onStop()
    leave()
  }

  private fun leave() {
    main.removeCallbacksAndMessages(null)
    web?.onPause()
    if (!isFinishing) finishAndRemoveTask()
  }

  override fun onDestroy() {
    main.removeCallbacksAndMessages(null)
    if (asked) unregisterReceiver(toggle)
    if (current === this) current = null
    web?.destroy()
    web = null
    super.onDestroy()
  }
}
