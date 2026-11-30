package io.github.fes.festerm.tests;

import android.app.Activity;
import android.app.Application;
import android.app.Instrumentation;
import android.content.Intent;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import io.github.fes.festerm.FestermActivity;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Paths;
import java.util.UUID;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

/** Focused opt-in invocation; no authority or native handle crosses this hook. */
public final class RootFactorySmoke extends Instrumentation {
    @Override public void onCreate(Bundle arguments) {
        super.onCreate(arguments);
        start();
    }

    @Override public void onStart() {
        Bundle result = new Bundle();
        try {
            FestermActivity activity = (FestermActivity) startActivitySync(
                new Intent(getTargetContext(), FestermActivity.class)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            waitForIdleSync();
            Thread.sleep(2000);
            int uid = android.os.Process.myUid();
            String domain = new String(Files.readAllBytes(Paths.get("/proc/self/attr/current")),
                StandardCharsets.US_ASCII).trim();
            if (uid < 10000 || uid != activity.getApplicationInfo().uid
                || !(domain.startsWith("u:r:untrusted_app:")
                    || domain.startsWith("u:r:untrusted_app_"))) {
                throw new AssertionError();
            }
            Class<?> hook = Class.forName("io.github.fes.festerm.RecordingNativeTest");
            Object status = hook.getMethod("applicationPrivateRoot").invoke(null);
            if (!Integer.valueOf(0).equals(status)) throw new AssertionError();
            finishActivity(activity);
            Object detached = hook.getMethod("processStorageAfterActivity", String.class)
                .invoke(null, UUID.randomUUID().toString());
            if (!Integer.valueOf(0).equals(detached)) throw new AssertionError();
            result.putString("stream", "PASS: actual Rust current-app root factory before and after Activity destruction\n");
            finish(-1, result);
        } catch (Throwable failure) {
            result.putString("stream", "FAIL: actual Rust current-app root factory\n");
            finish(0, result);
        }
    }

    private static void finishActivity(FestermActivity activity) throws InterruptedException {
        CountDownLatch destroyed = new CountDownLatch(1);
        Application application = activity.getApplication();
        Application.ActivityLifecycleCallbacks watch = new Application.ActivityLifecycleCallbacks() {
            @Override public void onActivityCreated(Activity activity, Bundle saved) {}
            @Override public void onActivityStarted(Activity activity) {}
            @Override public void onActivityResumed(Activity activity) {}
            @Override public void onActivityPaused(Activity activity) {}
            @Override public void onActivityStopped(Activity activity) {}
            @Override public void onActivitySaveInstanceState(Activity activity, Bundle saved) {}
            @Override public void onActivityDestroyed(Activity activity) {}
            @Override public void onActivityPostDestroyed(Activity finished) {
                if (finished == activity) destroyed.countDown();
            }
        };
        application.registerActivityLifecycleCallbacks(watch);
        try {
            new Handler(Looper.getMainLooper()).post(activity::finish);
            if (!destroyed.await(10, TimeUnit.SECONDS)) throw new AssertionError();
        } finally {
            application.unregisterActivityLifecycleCallbacks(watch);
        }
    }
}
