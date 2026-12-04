package com.wlx.hashimemo;

import android.app.NativeActivity;
import android.os.Build;
import android.os.Bundle;
import android.view.WindowInsets;

public class MainActivity extends NativeActivity {
    static {
        System.loadLibrary("hashimemo");
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        if (Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                    android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT,
                    this::nativeBack);
        }
        getWindow().getDecorView().setOnApplyWindowInsetsListener((view, insets) -> {
            if (Build.VERSION.SDK_INT >= 30) {
                android.graphics.Insets bars = insets.getInsets(
                        WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
                nativeInsets(bars.left, bars.top, bars.right, bars.bottom);
                android.graphics.Insets ime = insets.getInsets(WindowInsets.Type.ime());
                nativeIme(ime.bottom);
            } else {
                nativeInsets(
                        insets.getSystemWindowInsetLeft(),
                        insets.getSystemWindowInsetTop(),
                        insets.getSystemWindowInsetRight(),
                        insets.getSystemWindowInsetBottom());
                nativeIme(0);
            }
            return insets;
        });
        getWindow().getDecorView().requestApplyInsets();
    }

    @Override
    protected void onResume() {
        super.onResume();
        BubbleService.hideBubble(this);
        BubbleService.resetPosition(this);
    }

    @Override
    protected void onPause() {
        super.onPause();
        android.util.Log.i("HashiMemoBubble", "activity onPause finishing=" + isFinishing()
                + " changing=" + isChangingConfigurations());
        if (isFinishing() || isChangingConfigurations()) {
            return;
        }
        if (Build.VERSION.SDK_INT >= 26 && isInPictureInPictureMode()) {
            return;
        }
        BubbleService.showBubble(this);
    }

    @Override
    public void onBackPressed() {
        nativeBack();
    }

    private native void nativeBack();

    private native void nativeInsets(int left, int top, int right, int bottom);

    private native void nativeIme(int bottom);
}
