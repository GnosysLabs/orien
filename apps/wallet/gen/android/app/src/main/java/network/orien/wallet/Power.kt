package network.orien.wallet

import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.BatteryManager
import android.os.Build
import android.os.PowerManager

/**
 * What mining on the phone watches: whether it is on a charger, how warm
 * its battery is, and Android's own word on its temperature. Called from
 * the app's Rust (mine_guard.rs), never from the page.
 */
object Power {
  /** "charging,battery,thermal": 1 or 0, tenths of a degree Celsius, and
   *  Android's thermal status (0 cool, 2 "moderate" and up hot), or -1. */
  @JvmStatic
  fun state(): String {
    val context = Bio.activity?.applicationContext ?: return ""
    val battery = context.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED)) ?: return ""
    val plugged = battery.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0) != 0
    val temperature = battery.getIntExtra(BatteryManager.EXTRA_TEMPERATURE, 0)
    val thermal = if (Build.VERSION.SDK_INT >= 29) {
      (context.getSystemService(Context.POWER_SERVICE) as PowerManager).currentThermalStatus
    } else -1
    return "${if (plugged) 1 else 0},$temperature,$thermal"
  }
}
