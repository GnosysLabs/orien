package network.orien.wallet

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import androidx.core.app.ActivityCompat
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat

/**
 * Mining with the screen off: while mining is on, a notification says so
 * and a foreground service keeps Android from stopping the app; while it
 * actually mines (not paused for the charger or heat), the processor stays
 * awake. Called from the app's Rust (mine_guard.rs), never from the page.
 */
object Mine {
  const val CHANNEL = "mining"
  @Volatile var text: String = "Mining ORN"
  @Volatile var awake: Boolean = false
  private var shown: Pair<String, Boolean>? = null
  private var asked = false

  /** Shows (or updates) the notification with `words`; keeps the processor
   *  awake while `mining`. */
  @JvmStatic
  fun show(words: String, mining: Boolean) {
    if (shown == Pair(words, mining)) return
    shown = Pair(words, mining)
    val activity = Bio.activity ?: return
    val context = activity.applicationContext
    text = words
    awake = mining
    // Android 13 and later ask before an app shows notifications; mining
    // runs either way, the notification just stays out of sight.
    if (Build.VERSION.SDK_INT >= 33 && !asked &&
        ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
      asked = true
      activity.runOnUiThread { ActivityCompat.requestPermissions(activity, arrayOf(Manifest.permission.POST_NOTIFICATIONS), 41) }
    }
    ContextCompat.startForegroundService(context, Intent(context, MineService::class.java))
  }

  @JvmStatic
  fun hide() {
    shown = null
    val context = Bio.activity?.applicationContext ?: return
    context.stopService(Intent(context, MineService::class.java))
  }

  fun notification(context: Context): Notification {
    val manager = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
    if (Build.VERSION.SDK_INT >= 26 && manager.getNotificationChannel(CHANNEL) == null) {
      manager.createNotificationChannel(NotificationChannel(CHANNEL, "Mining", NotificationManager.IMPORTANCE_LOW).apply {
        description = "Shows while Orien Wallet mines ORN"
        setShowBadge(false)
      })
    }
    val open = PendingIntent.getActivity(context, 0,
      Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
      PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    return NotificationCompat.Builder(context, CHANNEL)
      .setSmallIcon(R.drawable.ic_mining)
      .setContentTitle(text)
      .setContentText("Open Orien Wallet to change or stop it")
      .setContentIntent(open)
      .setOngoing(true)
      .setOnlyAlertOnce(true)
      .setSilent(true)
      .build()
  }
}

class MineService : Service() {
  private var lock: PowerManager.WakeLock? = null

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    val notification = Mine.notification(this)
    if (Build.VERSION.SDK_INT >= 34) {
      startForeground(1, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
    } else {
      startForeground(1, notification)
    }
    if (Mine.awake && lock == null) {
      lock = (getSystemService(Context.POWER_SERVICE) as PowerManager)
        .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "orien:mining").apply { acquire() }
    } else if (!Mine.awake) {
      lock?.release()
      lock = null
    }
    return START_NOT_STICKY
  }

  override fun onDestroy() {
    lock?.release()
    lock = null
    super.onDestroy()
  }
}
