package app.songnotes.collab

import android.Manifest
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Intent
import android.content.pm.PackageManager
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Bundle
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel

/** The Android side of the app: loads the Rust library, and answers Dart's platform calls
 *  (permissions, notifications, the talkback foreground service, sharing, opened links). */
class MainActivity : FlutterActivity() {
    private external fun nativeInit(context: android.content.Context)

    private var channel: MethodChannel? = null
    private var pendingPermissions: MethodChannel.Result? = null
    private var initialLink: String? = null
    // Wi-Fi drops multicast without a lock, and local discovery (mDNS) needs it.
    private var multicast: WifiManager.MulticastLock? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        // Load the Rust library through the JVM so its JNI entry points are bound, then hand it the Context.
        System.loadLibrary("collab_bridge")
        nativeInit(applicationContext)
        initialLink = intent?.dataString
        super.onCreate(savedInstanceState)
        multicast = (applicationContext.getSystemService(WIFI_SERVICE) as? WifiManager)
            ?.createMulticastLock("songnotes-collab")
            ?.apply { setReferenceCounted(false); acquire() }
    }

    override fun onDestroy() {
        multicast?.takeIf { it.isHeld }?.release()
        multicast = null
        super.onDestroy()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        intent.dataString?.let { channel?.invokeMethod("link", it) }
    }

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        val ch = MethodChannel(flutterEngine.dartExecutor.binaryMessenger, "songnotes/collab")
        channel = ch
        ch.setMethodCallHandler { call, result ->
            when (call.method) {
                "askPermissions" -> askPermissions(result)
                "notify" -> {
                    notify(call.argument<Int>("id") ?: 0, call.argument<String>("title") ?: "", call.argument<String>("body") ?: "")
                    result.success(null)
                }
                "talkService" -> {
                    val text = call.argument<String>("text")
                    val i = Intent(this, TalkService::class.java)
                    try {
                        if (text == null) {
                            stopService(i)
                        } else {
                            i.putExtra("text", text)
                            if (Build.VERSION.SDK_INT >= 26) startForegroundService(i) else startService(i)
                        }
                        result.success(null)
                    } catch (e: Exception) {
                        result.error("service", e.toString(), null)
                    }
                }
                "share" -> {
                    val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, call.argument<String>("text"))
                    startActivity(Intent.createChooser(send, "Share"))
                    result.success(null)
                }
                "initialLink" -> {
                    result.success(initialLink)
                    initialLink = null
                }
                else -> result.notImplemented()
            }
        }
    }

    private fun askPermissions(result: MethodChannel.Result) {
        val want = mutableListOf(Manifest.permission.RECORD_AUDIO)
        if (Build.VERSION.SDK_INT >= 33) want.add(Manifest.permission.POST_NOTIFICATIONS)
        val missing = want.filter { checkSelfPermission(it) != PackageManager.PERMISSION_GRANTED }
        if (missing.isEmpty()) {
            result.success(null)
            return
        }
        pendingPermissions = result
        requestPermissions(missing.toTypedArray(), 7)
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode == 7) {
            pendingPermissions?.success(null)
            pendingPermissions = null
        }
    }

    private fun notify(id: Int, title: String, body: String) {
        val nm = getSystemService(NotificationManager::class.java)
        if (Build.VERSION.SDK_INT >= 26) {
            nm.createNotificationChannel(NotificationChannel(EVENTS, "Requests and messages", NotificationManager.IMPORTANCE_HIGH))
        }
        val open = PendingIntent.getActivity(
            this, 0, Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP), PendingIntent.FLAG_IMMUTABLE,
        )
        val b = if (Build.VERSION.SDK_INT >= 26) android.app.Notification.Builder(this, EVENTS) else @Suppress("DEPRECATION") android.app.Notification.Builder(this)
        val n = b.setSmallIcon(R.mipmap.ic_launcher).setContentTitle(title).setContentText(body).setAutoCancel(true).setContentIntent(open).build()
        try {
            nm.notify(id, n)
        } catch (e: SecurityException) {
            // notifications not allowed; the app still shows everything on screen
        }
    }

    companion object {
        const val EVENTS = "events"
    }
}
