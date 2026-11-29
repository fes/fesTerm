package io.github.fes.festerm;

import android.app.KeyguardManager;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.ServiceInfo;
import android.net.Uri;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.PowerManager;
import java.util.UUID;

/** Supplies an Android execution window for real transfers owned by Rust. */
public final class BackgroundTransferService extends Service {
    static { System.loadLibrary("festerm_android"); }

    private static final String CHANNEL = "files-transfers";
    private static final int NOTIFICATION_ID = 710;
    private static final String EXTRA_PROCESS = "transfer_process";
    private static final String EXTRA_TOKEN = "transfer_token";
    private static final String EXTRA_CANCEL_TARGETS = "transfer_cancel_targets";
    private static final int SYSTEM_STOPPED = 0, USER_CANCELLED = 1, DEVICE_LOCKED = 2;
    // Android may deliver a queued intent after process death. A token belongs
    // only to the process that registered its native attempt.
    private static final String PROCESS = UUID.randomUUID().toString();
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static BackgroundTransferService running;

    private final BackgroundTransferProgress progress = new BackgroundTransferProgress();
    private final Runnable refreshProgress = this::publishProgress;
    private NotificationManager notifications;
    private PendingIntent cancelAction;
    private boolean screenReceiverRegistered, foreground;
    private int latestStart;

    private static native boolean nativeStarted(long token);
    private static native void nativeStopped(long token, int reason);

    private final BroadcastReceiver screenOff = new BroadcastReceiver() {
        @Override public void onReceive(Context context, Intent intent) {
            if (Intent.ACTION_SCREEN_OFF.equals(intent.getAction())) retireAll(DEVICE_LOCKED);
        }
    };

    static boolean deviceAvailable(Context context) {
        KeyguardManager keyguard = context.getSystemService(KeyguardManager.class);
        PowerManager power = context.getSystemService(PowerManager.class);
        return keyguard != null && power != null && !keyguard.isDeviceLocked() && power.isInteractive();
    }

    /** This object may outlive the Activity which requested the transfer. */
    public static final class Dispatcher {
        private final Context application;

        Dispatcher(Context application) {
            this.application = application;
        }

        boolean start(long token) {
            Intent intent = new Intent(application, BackgroundTransferService.class)
                .putExtra(EXTRA_PROCESS, PROCESS).putExtra(EXTRA_TOKEN, token);
            try {
                return application.startForegroundService(intent) != null;
            } catch (IllegalStateException | SecurityException failure) {
                return false;
            }
        }

        public void updateProgress(long token, long completed, long total) {
            MAIN.post(() -> {
                if (running != null && running.progress.update(token, completed, total)) {
                    running.scheduleProgress();
                }
            });
        }

        public void finish(long token) {
            MAIN.post(() -> {
                if (running != null && running.progress.remove(token)) running.membersChanged();
            });
        }
    }

    public static final class CancelReceiver extends BroadcastReceiver {
        @Override public void onReceive(Context context, Intent intent) {
            if (running == null || !PROCESS.equals(intent.getStringExtra(EXTRA_PROCESS))) return;
            long[] targets = intent.getLongArrayExtra(EXTRA_CANCEL_TARGETS);
            if (targets != null) running.retire(targets, USER_CANCELLED);
        }
    }

    @Override public void onCreate() {
        super.onCreate();
        running = this;
        notifications = getSystemService(NotificationManager.class);
        NotificationChannel channel = new NotificationChannel(
            CHANNEL, "File transfers", NotificationManager.IMPORTANCE_LOW);
        channel.setLockscreenVisibility(Notification.VISIBILITY_SECRET);
        notifications.createNotificationChannel(channel);
        IntentFilter filter = new IntentFilter(Intent.ACTION_SCREEN_OFF);
        if (Build.VERSION.SDK_INT >= 33) registerReceiver(screenOff, filter, Context.RECEIVER_NOT_EXPORTED);
        else registerReceiver(screenOff, filter);
        screenReceiverRegistered = true;
    }

    @Override public IBinder onBind(Intent intent) { return null; }

    @Override public int onStartCommand(Intent intent, int flags, int startId) {
        latestStart = startId;
        long token = intent != null && PROCESS.equals(intent.getStringExtra(EXTRA_PROCESS))
            ? intent.getLongExtra(EXTRA_TOKEN, 0) : 0;
        // Even a delayed start whose worker expired must satisfy Android's
        // startForegroundService contract before stopping the service.
        if (!foreground) {
            try {
                startForeground(NOTIFICATION_ID, notification(), ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC);
                foreground = true;
            } catch (IllegalStateException | SecurityException failure) {
                if (token > 0) nativeStopped(token, SYSTEM_STOPPED);
                stopSelfResult(startId);
                return START_NOT_STICKY;
            }
        }
        if (token > 0 && progress.add(token)) {
            if (!deviceAvailable(this)) {
                retire(new long[] {token}, DEVICE_LOCKED);
            } else if (nativeStarted(token)) {
                membersChanged();
            } else {
                progress.remove(token);
                membersChanged();
            }
        } else if (progress.isEmpty()) {
            stopSelfResult(startId);
        }
        return START_NOT_STICKY;
    }

    @Override public void onTimeout(int startId, int foregroundServiceType) {
        // Android 15+ requires an immediate stop after the dataSync time limit.
        foreground = false;
        stopSelf();
        MAIN.removeCallbacks(refreshProgress);
        clearCancelAction();
        retireMembers(progress.tokens(), SYSTEM_STOPPED);
    }

    @Override public void onDestroy() {
        if (running == this) running = null;
        if (screenReceiverRegistered) unregisterReceiver(screenOff);
        MAIN.removeCallbacks(refreshProgress);
        clearCancelAction();
        retireMembers(progress.tokens(), SYSTEM_STOPPED);
        super.onDestroy();
    }

    private void retireAll(int reason) {
        retire(progress.tokens(), reason);
    }

    private void retire(long[] targets, int reason) {
        if (retireMembers(targets, reason)) membersChanged();
    }

    private boolean retireMembers(long[] targets, int reason) {
        boolean changed = false;
        for (long token : targets) {
            if (progress.remove(token)) {
                changed = true;
                nativeStopped(token, reason);
            }
        }
        return changed;
    }

    private void clearCancelAction() {
        if (cancelAction != null) {
            cancelAction.cancel();
            cancelAction = null;
        }
    }

    private void membersChanged() {
        clearCancelAction();
        if (progress.isEmpty()) {
            MAIN.removeCallbacks(refreshProgress);
            // Android uses this start ID to protect a newer start already in flight.
            stopSelfResult(latestStart);
            return;
        }
        Intent intent = new Intent(this, CancelReceiver.class)
            .setData(Uri.fromParts("festerm-transfer", UUID.randomUUID().toString(), null))
            .putExtra(EXTRA_PROCESS, PROCESS).putExtra(EXTRA_CANCEL_TARGETS, progress.tokens());
        cancelAction = PendingIntent.getBroadcast(this, 0, intent, PendingIntent.FLAG_IMMUTABLE);
        publishProgress();
    }

    private void scheduleProgress() {
        if (!MAIN.hasCallbacks(refreshProgress)) MAIN.postDelayed(refreshProgress, 250);
    }

    private void publishProgress() {
        MAIN.removeCallbacks(refreshProgress);
        if (foreground && !progress.isEmpty()) notifications.notify(NOTIFICATION_ID, notification());
    }

    private Notification notification() {
        int scaled = progress.scaledProgress();
        Notification.Builder builder = new Notification.Builder(this, CHANNEL)
            .setContentTitle("File transfers")
            .setSmallIcon(android.R.drawable.stat_notify_sync)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setVisibility(Notification.VISIBILITY_SECRET)
            .setProgress(BackgroundTransferProgress.SCALE, Math.max(0, scaled), scaled < 0);
        if (cancelAction != null) {
            builder.addAction(new Notification.Action.Builder(null, "Cancel transfers", cancelAction).build());
        }
        return builder.build();
    }
}
