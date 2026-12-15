package network.orien.wallet

import android.content.Intent
import androidx.core.content.FileProvider
import java.io.File

/**
 * Installing a newer Orien Wallet. Android copies come from orien.network,
 * not the Play Store: the app's Rust downloads the new copy into the app's
 * own cache and checks Orien's update signature, then this hands it to
 * Android's installer, which asks the person to tap Install. Android itself
 * installs it only if it is signed with the same Android key as this copy,
 * and keeps the wallets. Called from the app's Rust, never from the page.
 */
object Updates {
  /** Where a downloaded update is saved: a folder the file provider shares. */
  @JvmStatic
  fun file(): String? {
    val activity = Bio.activity ?: return null
    val dir = File(activity.cacheDir, "updates")
    dir.mkdirs()
    return File(dir, "Orien-Wallet.apk").absolutePath
  }

  /** Opens Android's installer on the downloaded copy. */
  @JvmStatic
  fun install(path: String): Boolean {
    val activity = Bio.activity ?: return false
    return try {
      val uri = FileProvider.getUriForFile(activity, activity.packageName + ".fileprovider", File(path))
      val intent = Intent(Intent.ACTION_VIEW)
        .setDataAndType(uri, "application/vnd.android.package-archive")
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
      activity.startActivity(intent)
      true
    } catch (e: Exception) {
      false
    }
  }
}
