package network.orien.wallet

import android.os.Bundle
import android.view.View
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    val content = findViewById<View>(android.R.id.content)
    ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
      // Keep inputs above the keyboard. Forward cutout insets to the WebView
      // so the wallet's safe-area CSS protects controls over a full-bleed background.
      val ime = WindowInsetsCompat.Type.ime()
      view.setPadding(0, 0, 0, insets.getInsets(ime).bottom)
      WindowInsetsCompat.Builder(insets)
        .setInsets(ime, androidx.core.graphics.Insets.NONE)
        .build()
    }
    hideSystemBars()
    ViewCompat.requestApplyInsets(content)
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
