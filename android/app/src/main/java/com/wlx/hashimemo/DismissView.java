package com.wlx.hashimemo;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.view.View;

public class DismissView extends View {
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint cross = new Paint(Paint.ANTI_ALIAS_FLAG);

    public DismissView(Context context) {
        super(context);
        cross.setColor(0xFFFFFFFF);
        cross.setStrokeWidth(dp(3));
        cross.setStrokeCap(Paint.Cap.ROUND);
        cross.setStyle(Paint.Style.STROKE);
    }

    @Override
    protected void onDraw(Canvas canvas) {
        super.onDraw(canvas);
        float cx = getWidth() / 2f;
        float cy = getHeight() / 2f;
        float radius = Math.min(getWidth(), getHeight()) * 0.42f;
        paint.setColor(0xCC1E1E2E);
        paint.setStyle(Paint.Style.FILL);
        canvas.drawCircle(cx, cy, radius, paint);
        paint.setStyle(Paint.Style.STROKE);
        paint.setStrokeWidth(dp(1.5f));
        paint.setColor(0x66FFFFFF);
        canvas.drawCircle(cx, cy, radius, paint);
        float arm = radius * 0.32f;
        canvas.drawLine(cx - arm, cy - arm, cx + arm, cy + arm, cross);
        canvas.drawLine(cx + arm, cy - arm, cx - arm, cy + arm, cross);
    }

    private float dp(float value) {
        return value * getResources().getDisplayMetrics().density;
    }
}
