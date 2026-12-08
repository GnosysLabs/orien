package network.orien.wallet

import android.Manifest
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.app.ActivityCompat
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import com.google.firebase.messaging.FirebaseMessaging
import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage

/**
 * Notifications on Android, even with the app closed: ORN received, mined,
 * messages, red envelopes, as on iPhones. Firebase gives this phone a
 * token; the app's Rust (push_android.rs) reads it with token() and hands
 * it to the Market server with the wallets' addresses, and the server asks
 * Firebase to show what arrives. A build without google-services.json has
 * no Firebase, and simply goes without.
 */
object Push {
  const val CHANNEL = "orien"
  @Volatile private var token: String = ""
  private var asked = false

  /** Called from Rust as the wallet opens: asks to show notifications
   *  (Android 13 and later) and for this phone's token. */
  @JvmStatic
  fun start() {
    val activity = Bio.activity ?: return
    val context = activity.applicationContext
    channel(context)
    if (Build.VERSION.SDK_INT >= 33 && !asked &&
        ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
      asked = true
      activity.runOnUiThread { ActivityCompat.requestPermissions(activity, arrayOf(Manifest.permission.POST_NOTIFICATIONS), 42) }
    }
    try {
      FirebaseMessaging.getInstance().token.addOnSuccessListener { found -> if (!found.isNullOrEmpty()) token = found }
    } catch (e: Exception) {
      // No Firebase in this build: no notifications, nothing else changes.
    }
  }

  /** This phone's token, or "" until Firebase has given one. */
  @JvmStatic
  fun token(): String = token

  fun replaced(found: String) { token = found }

  fun channel(context: Context) {
    if (Build.VERSION.SDK_INT < 26) return
    val manager = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
    if (manager.getNotificationChannel(CHANNEL) != null) return
    manager.createNotificationChannel(NotificationChannel(CHANNEL, "Payments and messages", NotificationManager.IMPORTANCE_HIGH).apply {
      description = "ORN you receive, messages and red envelopes"
    })
  }

  /** Shows a notification that arrived while the app was open (Android
   *  shows the others itself). A tap opens the wallet. */
  fun show(context: Context, title: String, body: String) {
    if (Build.VERSION.SDK_INT >= 33 &&
        ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) return
    channel(context)
    val open = PendingIntent.getActivity(context, 1,
      Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
      PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    val notification = NotificationCompat.Builder(context, CHANNEL)
      .setSmallIcon(R.drawable.ic_notification)
      .setContentTitle(title)
      .setContentText(body)
      .setStyle(NotificationCompat.BigTextStyle().bigText(body))
      .setContentIntent(open)
      .setAutoCancel(true)
      .setPriority(NotificationCompat.PRIORITY_HIGH)
      .build()
    try {
      NotificationManagerCompat.from(context).notify((System.currentTimeMillis() % Int.MAX_VALUE).toInt(), notification)
    } catch (e: SecurityException) {}
  }
}

/** Firebase's messages for this phone. */
class PushService : FirebaseMessagingService() {
  // A new token: the next sync with the server (which the wallet does as it
  // opens and as wallets change) sends it.
  override fun onNewToken(found: String) = Push.replaced(found)

  override fun onMessageReceived(message: RemoteMessage) {
    val shown = message.notification ?: return
    Push.show(this, shown.title ?: "Orien Wallet", shown.body ?: return)
  }
}
