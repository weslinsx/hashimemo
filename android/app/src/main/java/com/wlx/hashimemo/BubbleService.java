package com.wlx.hashimemo;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.ServiceInfo;
import android.graphics.PixelFormat;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.SystemClock;
import android.os.VibrationEffect;
import android.os.Vibrator;
import android.provider.Settings;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewConfiguration;
import android.view.WindowManager;
import android.widget.PopupMenu;

public class BubbleService extends Service implements View.OnTouchListener {
    public static final String ACTION_SHOW = "com.wlx.hashimemo.action.SHOW_BUBBLE";
    public static final String ACTION_HIDE = "com.wlx.hashimemo.action.HIDE_BUBBLE";
    public static final String ACTION_STOP = "com.wlx.hashimemo.action.STOP_BUBBLE";
    public static final String ACTION_RESET = "com.wlx.hashimemo.action.RESET_POSITION";

    private static final String CHANNEL = "hashimemo_bubble";
    private static final String PREFS = "hashimemo_bubble";
    private static final int NOTIF_ID = 0x484d;
    private static volatile boolean running;

    private final Handler handler = new Handler(Looper.getMainLooper());
    private WindowManager windowManager;
    private BubbleView bubble;
    private WindowManager.LayoutParams params;
    private DismissView dismiss;
    private WindowManager.LayoutParams dismissParams;
    private Runnable longPress;
    private boolean moved;
    private boolean longPressed;
    private boolean overDismiss;
    private boolean inDismissZone;
    private float downRawX;
    private float downRawY;
    private int startX;
    private int startY;
    private long downAt;

    public static void showBubble(Context context) {
        showBubble(context, false);
    }

    public static void showBubble(Context context, boolean force) {
        boolean allowed = Settings.canDrawOverlays(context);
        android.util.Log.i("HashiMemoBubble", "showBubble overlay=" + allowed + " force=" + force);
        if (!allowed) {
            return;
        }
        SharedPreferences prefs = context.getSharedPreferences(PREFS, MODE_PRIVATE);
        if (force) {
            prefs.edit().putBoolean("enabled", true).apply();
        } else if (!prefs.getBoolean("enabled", true)) {
            return;
        }
        Intent intent = new Intent(context, BubbleService.class).setAction(ACTION_SHOW);
        try {
            if (Build.VERSION.SDK_INT >= 26) {
                context.startForegroundService(intent);
            } else {
                context.startService(intent);
            }
            android.util.Log.i("HashiMemoBubble", "startForegroundService sent");
        } catch (RuntimeException error) {
            android.util.Log.w("HashiMemoBubble", "startForegroundService denied", error);
        }
    }

    public static void hideBubble(Context context) {
        if (!running || !Settings.canDrawOverlays(context)) {
            return;
        }
        context.startService(new Intent(context, BubbleService.class).setAction(ACTION_HIDE));
    }

    public static void resetPosition(Context context) {
        SharedPreferences prefs = context.getSharedPreferences(PREFS, MODE_PRIVATE);
        prefs.edit().remove("x").remove("y").apply();
        if (running && Settings.canDrawOverlays(context)) {
            try {
                context.startService(
                        new Intent(context, BubbleService.class).setAction(ACTION_RESET));
            } catch (RuntimeException ignored) {
            }
        }
    }

    @Override
    public void onCreate() {
        super.onCreate();
        running = true;
        android.util.Log.i("HashiMemoBubble", "service onCreate");
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        String action = intent == null ? null : intent.getAction();
        android.util.Log.i("HashiMemoBubble", "service onStartCommand action=" + action);
        if (ACTION_STOP.equals(action)) {
            getSharedPreferences(PREFS, MODE_PRIVATE).edit().putBoolean("enabled", false).apply();
            removeBubble();
            stopForeground(true);
            stopSelf();
            return START_NOT_STICKY;
        }
        if (ACTION_HIDE.equals(action)) {
            removeBubble();
            return START_STICKY;
        }
        if (ACTION_RESET.equals(action)) {
            resetBubblePosition();
            return START_STICKY;
        }
        if (action == null) {
            boolean enabled = getSharedPreferences(PREFS, MODE_PRIVATE)
                    .getBoolean("enabled", true);
            if (!enabled) {
                stopSelf();
                return START_NOT_STICKY;
            }
            startForegroundNow();
            return START_STICKY;
        }
        startForegroundNow();
        if (Settings.canDrawOverlays(this)) {
            addBubble();
        }
        return START_STICKY;
    }

    @Override
    public void onDestroy() {
        running = false;
        handler.removeCallbacksAndMessages(null);
        removeBubble();
        stopForeground(true);
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    private void startForegroundNow() {
        Notification notification = buildNotification();
        if (Build.VERSION.SDK_INT >= 34) {
            startForeground(NOTIF_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE);
        } else {
            startForeground(NOTIF_ID, notification);
        }
    }

    private Notification buildNotification() {
        NotificationManager manager = getSystemService(NotificationManager.class);
        NotificationChannel channel = new NotificationChannel(
                CHANNEL, "Bolha flutuante", NotificationManager.IMPORTANCE_LOW);
        channel.setDescription("Mantém a bolha do HashiMemo por cima dos outros apps.");
        channel.setShowBadge(false);
        channel.setSound(null, null);
        channel.enableVibration(false);
        manager.createNotificationChannel(channel);

        Intent open = new Intent(this, MainActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_REORDER_TO_FRONT);
        PendingIntent pending = PendingIntent.getActivity(
                this, 0, open, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        PendingIntent close = PendingIntent.getService(
                this,
                1,
                new Intent(this, BubbleService.class).setAction(ACTION_STOP),
                PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        Notification.Action closeAction = new Notification.Action.Builder(
                android.graphics.drawable.Icon.createWithResource(this, R.drawable.ic_notification),
                "Fechar",
                close).build();

        return new Notification.Builder(this, CHANNEL)
                .setSmallIcon(R.drawable.ic_notification)
                .setContentTitle("HashiMemo")
                .setContentText("Toque para abrir")
                .setContentIntent(pending)
                .addAction(closeAction)
                .setOngoing(true)
                .setShowWhen(false)
                .setCategory(Notification.CATEGORY_SERVICE)
                .setVisibility(Notification.VISIBILITY_SECRET)
                .build();
    }

    private void addBubble() {
        if (bubble != null) {
            return;
        }
        windowManager = (WindowManager) getSystemService(WINDOW_SERVICE);

        int dismissSize = dp(96);
        dismissParams = new WindowManager.LayoutParams(
                dismissSize,
                dismissSize,
                WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
                WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE
                        | WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE
                        | WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN,
                PixelFormat.TRANSLUCENT);
        dismissParams.gravity = Gravity.TOP | Gravity.START;
        dismissParams.x = (screenWidth() - dismissSize) / 2;
        dismissParams.y = screenHeight() - navigationBarHeight() - dismissSize - dp(36);
        dismiss = new DismissView(this);
        dismiss.setVisibility(View.GONE);
        try {
            windowManager.addView(dismiss, dismissParams);
        } catch (RuntimeException error) {
            android.util.Log.w("HashiMemoBubble", "dismiss addView failed", error);
            dismiss = null;
            dismissParams = null;
        }

        int size = dp(72);
        params = new WindowManager.LayoutParams(
                size,
                size,
                WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
                WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE
                        | WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN,
                PixelFormat.TRANSLUCENT);
        params.gravity = Gravity.TOP | Gravity.START;

        SharedPreferences prefs = getSharedPreferences(PREFS, MODE_PRIVATE);
        params.x = prefs.getInt("x", screenWidth() - size - dp(12));
        params.y = prefs.getInt("y", statusBarHeight() + dp(120));
        clamp();

        bubble = new BubbleView(this);
        bubble.setOnTouchListener(this);
        try {
            windowManager.addView(bubble, params);
            android.util.Log.i("HashiMemoBubble", "addView ok at " + params.x + "," + params.y);
        } catch (RuntimeException error) {
            android.util.Log.w("HashiMemoBubble", "addView failed", error);
            bubble = null;
        }
    }

    private void resetBubblePosition() {
        getSharedPreferences(PREFS, MODE_PRIVATE).edit().remove("x").remove("y").apply();
        if (bubble == null || params == null) {
            return;
        }
        params.x = screenWidth() - params.width - dp(12);
        params.y = statusBarHeight() + dp(120);
        clamp();
        try {
            windowManager.updateViewLayout(bubble, params);
        } catch (RuntimeException ignored) {
        }
    }

    private void removeBubble() {
        removeBubble(true);
    }

    private void removeBubble(boolean save) {
        hideDismiss();
        if (bubble != null) {
            if (save) {
                savePosition();
            }
            try {
                windowManager.removeView(bubble);
            } catch (RuntimeException ignored) {
            }
            bubble = null;
        }
        if (dismiss != null) {
            try {
                windowManager.removeView(dismiss);
            } catch (RuntimeException ignored) {
            }
            dismiss = null;
            dismissParams = null;
        }
    }

    private void showDismiss() {
        if (dismiss == null) {
            return;
        }
        if (dismiss.getVisibility() != View.VISIBLE) {
            dismiss.setVisibility(View.VISIBLE);
            dismiss.setAlpha(0f);
            dismiss.animate().alpha(1f).setDuration(120).start();
        }
    }

    private void hideDismiss() {
        if (dismiss != null) {
            dismiss.setVisibility(View.GONE);
        }
        overDismiss = false;
        inDismissZone = false;
        if (bubble != null) {
            bubble.setScaleX(1f);
            bubble.setScaleY(1f);
        }
    }

    private void closeBubble() {
        getSharedPreferences(PREFS, MODE_PRIVATE)
                .edit()
                .putBoolean("enabled", false)
                .remove("x")
                .remove("y")
                .apply();
        hideDismiss();
        removeBubble(false);
        stopForeground(true);
        stopSelf();
    }

    private void vibrate() {
        Vibrator vibrator = (Vibrator) getSystemService(VIBRATOR_SERVICE);
        if (vibrator == null || !vibrator.hasVibrator()) {
            return;
        }
        if (Build.VERSION.SDK_INT >= 26) {
            vibrator.vibrate(VibrationEffect.createOneShot(
                    22, VibrationEffect.DEFAULT_AMPLITUDE));
        } else {
            vibrator.vibrate(22);
        }
    }

    private void restore() {
        savePosition();
        Intent intent = new Intent(this, MainActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_REORDER_TO_FRONT);
        startActivity(intent);
        removeBubble();
    }

    private void showMenu() {
        if (bubble == null) {
            return;
        }
        PopupMenu menu = new PopupMenu(
                new android.view.ContextThemeWrapper(this, android.R.style.Theme_DeviceDefault),
                bubble);
        SharedPreferences prefs = getSharedPreferences(PREFS, MODE_PRIVATE);
        boolean locked = prefs.getBoolean("locked", false);
        menu.getMenu().add(0, 1, 0, "Restaurar");
        menu.getMenu().add(0, 3, 1, locked ? "Desbloquear posição" : "Bloquear posição");
        menu.getMenu().add(0, 2, 2, "Fechar bolha");
        menu.setOnMenuItemClickListener(item -> {
            if (item.getItemId() == 1) {
                restore();
            } else if (item.getItemId() == 3) {
                prefs.edit().putBoolean("locked", !locked).apply();
                android.widget.Toast.makeText(
                        this,
                        locked ? "Posição liberada" : "Posição bloqueada",
                        android.widget.Toast.LENGTH_SHORT).show();
            } else if (item.getItemId() == 2) {
                getSharedPreferences(PREFS, MODE_PRIVATE).edit().putBoolean("enabled", false).apply();
                stopForeground(true);
                stopSelf();
            }
            return true;
        });
        try {
            menu.show();
        } catch (RuntimeException ignored) {
            removeBubble();
        }
    }

    @Override
    public boolean onTouch(View view, MotionEvent event) {
        boolean locked = getSharedPreferences(PREFS, MODE_PRIVATE)
                .getBoolean("locked", false);
        switch (event.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                downRawX = event.getRawX();
                downRawY = event.getRawY();
                startX = params.x;
                startY = params.y;
                downAt = SystemClock.uptimeMillis();
                moved = false;
                longPressed = false;
                overDismiss = false;
                inDismissZone = false;
                if (bubble != null) {
                    bubble.setScaleX(1f);
                    bubble.setScaleY(1f);
                }
                longPress = () -> {
                    longPressed = true;
                    showMenu();
                };
                handler.postDelayed(longPress, 520);
                return true;

            case MotionEvent.ACTION_MOVE: {
                float dx = event.getRawX() - downRawX;
                float dy = event.getRawY() - downRawY;
                int slop = ViewConfiguration.get(this).getScaledTouchSlop();
                if (!locked && (Math.abs(dx) > slop || Math.abs(dy) > slop)) {
                    moved = true;
                    handler.removeCallbacks(longPress);
                }
                if (moved && !locked) {
                    showDismiss();
                    params.x = startX + (int) dx;
                    params.y = startY + (int) dy;
                    clamp();
                    if (dismissParams != null
                            && dismiss != null
                            && dismiss.getVisibility() == View.VISIBLE) {
                        float bx = params.x + params.width / 2f;
                        float by = params.y + params.height / 2f;
                        float cx = dismissParams.x + dismissParams.width / 2f;
                        float cy = dismissParams.y + dismissParams.height / 2f;
                        float dist = (float) Math.hypot(bx - cx, by - cy);
                        if (dist < dp(130)) {
                            overDismiss = true;
                            if (!inDismissZone) {
                                inDismissZone = true;
                                vibrate();
                            }
                            params.x = (int) (cx - params.width / 2f);
                            params.y = (int) (cy - params.height / 2f);
                            bubble.setScaleX(1.15f);
                            bubble.setScaleY(1.15f);
                        } else if (inDismissZone) {
                            overDismiss = false;
                            inDismissZone = false;
                            bubble.setScaleX(1f);
                            bubble.setScaleY(1f);
                        }
                    }
                    try {
                        windowManager.updateViewLayout(bubble, params);
                    } catch (RuntimeException ignored) {
                    }
                }
                return true;
            }

            case MotionEvent.ACTION_UP:
                handler.removeCallbacks(longPress);
                if (overDismiss) {
                    closeBubble();
                    return true;
                }
                hideDismiss();
                if (!moved && !longPressed
                        && SystemClock.uptimeMillis() - downAt < 400) {
                    restore();
                } else if (moved && !locked) {
                    snapToEdge();
                }
                return true;

            case MotionEvent.ACTION_CANCEL:
                handler.removeCallbacks(longPress);
                hideDismiss();
                if (moved && !locked) {
                    snapToEdge();
                }
                return true;
        }
        return false;
    }

    private void snapToEdge() {
        int size = params.width;
        int margin = dp(12);
        params.x = params.x + size / 2 < screenWidth() / 2
                ? margin
                : screenWidth() - size - margin;
        clamp();
        try {
            windowManager.updateViewLayout(bubble, params);
        } catch (RuntimeException ignored) {
        }
        savePosition();
    }

    private void clamp() {
        int size = params.width;
        int margin = dp(12);
        int minY = statusBarHeight() + margin;
        int maxY = screenHeight() - navigationBarHeight() - size - margin;
        params.x = Math.max(margin, Math.min(params.x, screenWidth() - size - margin));
        params.y = Math.max(minY, Math.min(params.y, Math.max(minY, maxY)));
    }

    private void savePosition() {
        if (params == null) {
            return;
        }
        getSharedPreferences(PREFS, MODE_PRIVATE)
                .edit()
                .putInt("x", params.x)
                .putInt("y", params.y)
                .apply();
    }

    private int dp(int value) {
        return Math.round(getResources().getDisplayMetrics().density * value);
    }

    private int screenWidth() {
        return getResources().getDisplayMetrics().widthPixels;
    }

    private int screenHeight() {
        return getResources().getDisplayMetrics().heightPixels;
    }

    private int statusBarHeight() {
        int id = getResources().getIdentifier("status_bar_height", "dimen", "android");
        return id > 0 ? getResources().getDimensionPixelSize(id) : dp(24);
    }

    private int navigationBarHeight() {
        int id = getResources().getIdentifier("navigation_bar_height", "dimen", "android");
        return id > 0 ? getResources().getDimensionPixelSize(id) : dp(24);
    }
}
