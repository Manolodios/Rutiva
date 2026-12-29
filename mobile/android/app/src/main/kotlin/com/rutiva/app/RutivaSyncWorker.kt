package com.rutiva.app

import android.content.Context
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import io.flutter.FlutterInjector
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.embedding.engine.dart.DartExecutor
import io.flutter.plugin.common.MethodChannel
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import java.util.concurrent.TimeUnit

/**
 * Drains the offline SQLite scan & PoD queue even after the user closes the
 * app, whenever Android reports an active network connection.
 */
class RutivaSyncWorker(
    appContext: Context,
    params: WorkerParameters,
) : CoroutineWorker(appContext, params) {

    override suspend fun doWork(): Result {
        val drainedDeferred = CompletableDeferred<Boolean>()
        var engine: FlutterEngine? = null

        try {
            withContext(Dispatchers.Main) {
                val loader = FlutterInjector.instance().flutterLoader()
                loader.startInitialization(applicationContext)
                loader.ensureInitializationComplete(applicationContext, null)

                val flutterEngine = FlutterEngine(applicationContext)
                engine = flutterEngine

                MethodChannel(
                    flutterEngine.dartExecutor.binaryMessenger,
                    BG_CHANNEL,
                ).setMethodCallHandler { call, result ->
                    if (call.method == "done") {
                        val drained = call.argument<Boolean>("drained") ?: false
                        drainedDeferred.complete(drained)
                        result.success(null)
                    } else {
                        result.notImplemented()
                    }
                }

                val entrypoint = DartExecutor.DartEntrypoint(
                    loader.findAppBundlePath(),
                    "backgroundSyncMain",
                )
                flutterEngine.dartExecutor.executeDartEntrypoint(entrypoint)
            }

            val drained = withTimeoutOrNull(90_000L) {
                drainedDeferred.await()
            } ?: false

            return if (drained) Result.success() else Result.retry()
        } catch (_: Exception) {
            return Result.retry()
        } finally {
            val toDestroy = engine
            if (toDestroy != null) {
                withContext(Dispatchers.Main) {
                    toDestroy.destroy()
                }
            }
        }
    }

    companion object {
        private const val UNIQUE_WORK_NAME = "rutiva_offline_queue_sync"
        private const val BG_CHANNEL = "com.rutiva.app/bg_sync"

        fun schedule(context: Context) {
            val constraints = Constraints.Builder()
                .setRequiredNetworkType(NetworkType.CONNECTED)
                .build()

            val request = OneTimeWorkRequestBuilder<RutivaSyncWorker>()
                .setConstraints(constraints)
                .setBackoffCriteria(
                    BackoffPolicy.EXPONENTIAL,
                    30,
                    TimeUnit.SECONDS,
                )
                .build()

            WorkManager.getInstance(context.applicationContext)
                .enqueueUniqueWork(
                    UNIQUE_WORK_NAME,
                    ExistingWorkPolicy.KEEP,
                    request,
                )
        }

        fun cancel(context: Context) {
            WorkManager.getInstance(context.applicationContext)
                .cancelUniqueWork(UNIQUE_WORK_NAME)
        }
    }
}
