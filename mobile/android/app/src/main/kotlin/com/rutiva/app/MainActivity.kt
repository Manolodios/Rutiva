package com.rutiva.app

import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.SystemClock
import android.provider.Settings
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel

class MainActivity : FlutterActivity() {
    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        MethodChannel(
            flutterEngine.dartExecutor.binaryMessenger,
            "com.rutiva.app/clock",
        ).setMethodCallHandler { call, result ->
            when (call.method) {
                "read" -> {
                    val elapsed = SystemClock.elapsedRealtime()
                    val bootCount = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                        try {
                            Settings.Global.getInt(
                                contentResolver,
                                Settings.Global.BOOT_COUNT,
                                0,
                            )
                        } catch (_: Exception) {
                            0
                        }
                    } else {
                        0
                    }
                    result.success(
                        mapOf(
                            "elapsedMs" to elapsed,
                            "bootCount" to bootCount,
                        ),
                    )
                }
                else -> result.notImplemented()
            }
        }

        MethodChannel(
            flutterEngine.dartExecutor.binaryMessenger,
            "com.rutiva.app/system",
        ).setMethodCallHandler { call, result ->
            when (call.method) {
                "is64Bit" -> {
                    result.success(Build.SUPPORTED_64_BIT_ABIS.isNotEmpty())
                }
                "openUrl" -> {
                    val raw = call.argument<String>("url")?.trim()
                    val allowed = raw != null && (
                        raw.startsWith("https://") ||
                            raw.startsWith("http://") ||
                            raw.startsWith("geo:")
                    )
                    if (!allowed) {
                        result.success(false)
                        return@setMethodCallHandler
                    }
                    try {
                        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(raw)).apply {
                            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                        }
                        startActivity(intent)
                        result.success(true)
                    } catch (_: Exception) {
                        result.success(false)
                    }
                }
                "scheduleBackgroundSync" -> {
                    try {
                        RutivaSyncWorker.schedule(applicationContext)
                        result.success(true)
                    } catch (_: Exception) {
                        result.success(false)
                    }
                }
                "cancelBackgroundSync" -> {
                    try {
                        RutivaSyncWorker.cancel(applicationContext)
                        result.success(true)
                    } catch (_: Exception) {
                        result.success(false)
                    }
                }
                else -> result.notImplemented()
            }
        }
    }
}
