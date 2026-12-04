package com.wlx.hashimemo;

import android.animation.ValueAnimator;
import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import android.view.View;
import android.view.animation.AccelerateDecelerateInterpolator;

public class BubbleView extends View {
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
    private final Paint shadow = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Bitmap shell;
    private final Bitmap kami;
    private final ValueAnimator motion;
    private float breathe = 1f;
    private float lift = 0f;

    public BubbleView(Context context) {
        super(context);
        shell = BitmapFactory.decodeResource(context.getResources(), R.drawable.bolha);
        kami = BitmapFactory.decodeResource(context.getResources(), R.drawable.kami_dormindo);
        setLayerType(LAYER_TYPE_HARDWARE, null);
        motion = ValueAnimator.ofFloat(0f, 1f);
        motion.setDuration(2600);
        motion.setRepeatCount(ValueAnimator.INFINITE);
        motion.setRepeatMode(ValueAnimator.REVERSE);
        motion.setInterpolator(new AccelerateDecelerateInterpolator());
        motion.addUpdateListener(animation -> {
            float t = (float) animation.getAnimatedValue();
            breathe = 1f + 0.025f * t;
            lift = (t - 0.5f) * dp(4f);
            invalidate();
        });
    }

    @Override
    protected void onAttachedToWindow() {
        super.onAttachedToWindow();
        if (motion != null && !motion.isStarted()) {
            motion.start();
        }
    }

    @Override
    protected void onDetachedFromWindow() {
        super.onDetachedFromWindow();
        if (motion != null) {
            motion.cancel();
        }
    }

    @Override
    protected void onDraw(Canvas canvas) {
        super.onDraw(canvas);
        int width = getWidth();
        int height = getHeight();
        float radius = Math.min(width, height) * 0.46f;
        float offset = dp(2f);
        canvas.save();
        canvas.translate(0f, lift);
        canvas.scale(breathe, breathe, width / 2f, height / 2f);
        shadow.setColor(0x55000000);
        canvas.drawCircle(width / 2f, height / 2f + offset, radius, shadow);
        if (shell != null) {
            canvas.drawBitmap(shell, null, new RectF(0, 0, width, height), paint);
        } else {
            paint.setColor(0xFFCBA6F7);
            canvas.drawCircle(width / 2f, height / 2f, Math.min(width, height) / 2f, paint);
        }
        if (kami != null) {
            float pad = Math.min(width, height) * 0.10f;
            canvas.drawBitmap(
                    kami,
                    null,
                    new RectF(pad, pad, width - pad, height - pad),
                    paint);
        }
        canvas.restore();
    }

    private float dp(float value) {
        return value * getResources().getDisplayMetrics().density;
    }
}
