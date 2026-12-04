package network.orien.wallet

import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricManager.Authenticators
import androidx.biometric.BiometricPrompt
import androidx.core.content.ContextCompat
import androidx.fragment.app.FragmentActivity
import java.io.File
import java.security.KeyFactory
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.MessageDigest
import java.security.PrivateKey
import java.security.spec.MGF1ParameterSpec
import java.security.spec.X509EncodedKeySpec
import java.util.concurrent.CountDownLatch
import javax.crypto.Cipher
import javax.crypto.spec.OAEPParameterSpec
import javax.crypto.spec.PSource

/**
 * Fingerprint (or the phone's PIN) instead of typing a wallet's password:
 * Android's answer to the Keychain behind Face ID on iPhones. Each wallet's
 * password is sealed with the public half of a key pair in Android's own key
 * store; the private half opens it only for a few seconds after the person
 * proves themselves with the system's prompt. Called from the app's Rust,
 * never from the page.
 */
object Bio {
  @Volatile var activity: FragmentActivity? = null

  private const val KEY = "orien-wallet-passwords"
  private const val SECONDS = 15
  private const val CIPHER = "RSA/ECB/OAEPWithSHA-256AndMGF1Padding"
  private val OAEP = OAEPParameterSpec("SHA-256", "MGF1", MGF1ParameterSpec.SHA1, PSource.PSpecified.DEFAULT)

  private fun allowed(): Int =
    if (Build.VERSION.SDK_INT >= 30) Authenticators.BIOMETRIC_STRONG or Authenticators.DEVICE_CREDENTIAL
    else Authenticators.BIOMETRIC_STRONG

  /** Whether the phone can prove the person: a fingerprint, or on newer phones a screen lock. */
  @JvmStatic fun can(): Boolean {
    val a = activity ?: return false
    return BiometricManager.from(a).canAuthenticate(allowed()) == BiometricManager.BIOMETRIC_SUCCESS
  }

  private fun file(name: String): File {
    val a = activity ?: throw IllegalStateException("no activity")
    val hash = MessageDigest.getInstance("SHA-256").digest(name.toByteArray()).joinToString("") { "%02x".format(it) }
    return File(File(a.filesDir, "bio").apply { mkdirs() }, hash)
  }

  @JvmStatic fun has(name: String): Boolean = try { file(name).exists() } catch (_: Exception) { false }

  @JvmStatic fun forget(name: String) {
    try { file(name).delete() } catch (_: Exception) {}
  }

  private fun store(): KeyStore = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

  private fun pair(): KeyStore {
    val ks = store()
    if (!ks.containsAlias(KEY)) {
      val spec = KeyGenParameterSpec.Builder(KEY, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
        .setKeySize(2048)
        .setDigests(KeyProperties.DIGEST_SHA256, KeyProperties.DIGEST_SHA1)
        .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_RSA_OAEP)
        .setUserAuthenticationRequired(true)
        // A fingerprint added later must not lock the wallet out of its password.
        .apply { if (Build.VERSION.SDK_INT >= 24) setInvalidatedByBiometricEnrollment(false) }
        .apply {
          if (Build.VERSION.SDK_INT >= 30) setUserAuthenticationParameters(SECONDS, KeyProperties.AUTH_BIOMETRIC_STRONG or KeyProperties.AUTH_DEVICE_CREDENTIAL)
          else @Suppress("DEPRECATION") setUserAuthenticationValidityDurationSeconds(SECONDS)
        }
        .build()
      KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_RSA, "AndroidKeyStore").apply { initialize(spec) }.generateKeyPair()
    }
    return ks
  }

  /** Seals a password for this wallet. No prompt: sealing needs only the public half. */
  @JvmStatic fun keep(name: String, secret: ByteArray): Boolean = try {
    val stored = pair().getCertificate(KEY).publicKey
    val public = KeyFactory.getInstance(stored.algorithm).generatePublic(X509EncodedKeySpec(stored.encoded))
    val cipher = Cipher.getInstance(CIPHER).apply { init(Cipher.ENCRYPT_MODE, public, OAEP) }
    file(name).writeBytes(cipher.doFinal(secret))
    true
  } catch (_: Exception) { false }

  /** The password, within a few seconds of `ask`; null otherwise. */
  @JvmStatic fun read(name: String): ByteArray? = try {
    val sealed = file(name).takeIf { it.exists() }?.readBytes()
    if (sealed == null) null else {
      val key = store().getKey(KEY, null) as PrivateKey
      Cipher.getInstance(CIPHER).apply { init(Cipher.DECRYPT_MODE, key, OAEP) }.doFinal(sealed)
    }
  } catch (_: Exception) { null }

  /** The system's fingerprint prompt. Blocks the calling (never the main) thread until answered. */
  @JvmStatic fun ask(title: String, subtitle: String): Boolean {
    val a = activity ?: return false
    val done = CountDownLatch(1)
    var ok = false
    a.runOnUiThread {
      try {
        val prompt = BiometricPrompt(a, ContextCompat.getMainExecutor(a), object : BiometricPrompt.AuthenticationCallback() {
          override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) { ok = true; done.countDown() }
          override fun onAuthenticationError(code: Int, message: CharSequence) { done.countDown() }
        })
        val info = BiometricPrompt.PromptInfo.Builder()
          .setTitle(title)
          .setSubtitle(subtitle)
          .setAllowedAuthenticators(allowed())
          .apply { if (Build.VERSION.SDK_INT < 30) setNegativeButtonText("Cancel") }
          .build()
        prompt.authenticate(info)
      } catch (_: Exception) { done.countDown() }
    }
    done.await()
    return ok
  }
}
