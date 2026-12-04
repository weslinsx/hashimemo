package com.wlx.hashimemo;

import android.app.Activity;
import android.app.AlertDialog;
import android.app.PictureInPictureParams;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;
import android.util.Rational;

public final class BubbleBridge {
    private static final String PREFS = "hashimemo_bubble";

    private BubbleBridge() {}

    public static boolean minimize(Activity activity) {
        android.util.Log.i("HashiMemoBubble", "minimize overlay=" + Settings.canDrawOverlays(activity));
        SharedPreferences prefs = activity.getSharedPreferences(PREFS, Context.MODE_PRIVATE);
        if (needsNotificationPermission(activity)
                && !prefs.getBoolean("notif_asked", false)) {
            prefs.edit().putBoolean("notif_asked", true).apply();
            activity.runOnUiThread(() -> requestNotificationPermission(activity));
            return true;
        }
        if (Settings.canDrawOverlays(activity)) {
            activity.runOnUiThread(() -> {
                BubbleService.showBubble(activity, true);
                activity.moveTaskToBack(true);
            });
            return true;
        }
        if (!prefs.getBoolean("overlay_asked", false)) {
            prefs.edit().putBoolean("overlay_asked", true).apply();
            activity.runOnUiThread(() -> requestOverlay(activity));
            return true;
        }
        activity.runOnUiThread(() -> enterPip(activity));
        return true;
    }

    private static void requestOverlay(Activity activity) {
        new AlertDialog.Builder(activity)
                .setTitle("Bolha flutuante")
                .setMessage("Para a bolha ficar por cima de outros apps, permita que o HashiMemo exiba sobre outros apps.")
                .setPositiveButton("Permitir", (dialog, which) -> {
                    Intent intent = new Intent(
                            Settings.ACTION_MANAGE_OVERLAY_PERMISSION,
                            Uri.parse("package:" + activity.getPackageName()));
                    activity.startActivity(intent);
                })
                .setNegativeButton("Agora não", (dialog, which) -> enterPip(activity))
                .show();
    }

    private static void enterPip(Activity activity) {
        if (Build.VERSION.SDK_INT < 26) {
            return;
        }
        try {
            PictureInPictureParams params = new PictureInPictureParams.Builder()
                    .setAspectRatio(new Rational(1, 1))
                    .build();
            activity.setPictureInPictureParams(params);
            if (!activity.enterPictureInPictureMode(params)) {
                android.widget.Toast.makeText(
                        activity,
                        "Picture-in-Picture indisponível; permita a bolha nas configurações.",
                        android.widget.Toast.LENGTH_SHORT).show();
            }
        } catch (RuntimeException error) {
            android.widget.Toast.makeText(
                    activity,
                    "Picture-in-Picture indisponível; permita a bolha nas configurações.",
                    android.widget.Toast.LENGTH_SHORT).show();
        }
    }

    private static boolean needsNotificationPermission(Activity activity) {
        return Build.VERSION.SDK_INT >= 33
                && activity.checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS)
                != PackageManager.PERMISSION_GRANTED;
    }

    private static void requestNotificationPermission(Activity activity) {
        if (Build.VERSION.SDK_INT >= 33
                && activity.checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS)
                != PackageManager.PERMISSION_GRANTED) {
            activity.requestPermissions(
                    new String[]{android.Manifest.permission.POST_NOTIFICATIONS}, 2);
        }
    }
}
