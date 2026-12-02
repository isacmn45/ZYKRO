package com.zykro.inicio;

import android.content.Context;
import android.view.View;
import android.view.ViewGroup;
import android.view.animation.PathInterpolator;
import java.util.ArrayList;
import java.util.List;

/**
 * Acomoda los íconos de izquierda a derecha y pasa a la fila siguiente cuando no caben. El orden en
 * que se ven puede cambiar sin quitar las vistas (así no se corta el arrastre) y se mueven deslizando.
 */
class Mosaico extends ViewGroup {
    private final int espacio;
    private final List<View> orden = new ArrayList<>();
    private boolean animar;

    Mosaico(Context contexto, int espacio) {
        super(contexto);
        this.espacio = espacio;
        setClipChildren(false);
    }

    @Override
    public void onViewAdded(View hijo) {
        super.onViewAdded(hijo);
        orden.add(hijo);
    }

    @Override
    public void onViewRemoved(View hijo) {
        super.onViewRemoved(hijo);
        orden.remove(hijo);
    }

    int posicion(View hijo) {
        return orden.indexOf(hijo);
    }

    List<View> enOrden() {
        return orden;
    }

    /** En el siguiente acomodo, los íconos que cambien de sitio se deslizan hasta él. */
    void deslizar() {
        animar = true;
        requestLayout();
    }

    /** Pone el ícono en esa posición; los demás se deslizan a su sitio nuevo. */
    void mover(View hijo, int indice) {
        if (!orden.remove(hijo)) {
            return;
        }
        orden.add(Math.max(0, Math.min(indice, orden.size())), hijo);
        animar = true;
        requestLayout();
    }

    @Override
    protected void onMeasure(int anchoPedido, int altoPedido) {
        int ancho = MeasureSpec.getSize(anchoPedido);
        int libre = MeasureSpec.makeMeasureSpec(0, MeasureSpec.UNSPECIFIED);
        int x = 0, y = 0, altoFila = 0;
        for (View hijo : orden) {
            hijo.measure(libre, libre);
            int w = hijo.getMeasuredWidth(), h = hijo.getMeasuredHeight();
            if (x > 0 && x + w > ancho) {
                x = 0;
                y += altoFila + espacio;
                altoFila = 0;
            }
            x += w + espacio;
            altoFila = Math.max(altoFila, h);
        }
        setMeasuredDimension(ancho, orden.isEmpty() ? 0 : y + altoFila);
    }

    @Override
    protected void onLayout(boolean cambio, int l, int t, int r, int b) {
        int ancho = r - l;
        int x = 0, y = 0, altoFila = 0;
        for (View hijo : orden) {
            int w = hijo.getMeasuredWidth(), h = hijo.getMeasuredHeight();
            if (x > 0 && x + w > ancho) {
                x = 0;
                y += altoFila + espacio;
                altoFila = 0;
            }
            int antesX = hijo.getLeft(), antesY = hijo.getTop();
            boolean estaba = hijo.getWidth() > 0;
            hijo.layout(x, y, x + w, y + h);
            if (animar && estaba && (antesX != x || antesY != y)) {
                hijo.setTranslationX(hijo.getTranslationX() + antesX - x);
                hijo.setTranslationY(hijo.getTranslationY() + antesY - y);
                hijo.animate().translationX(0).translationY(0).setDuration(220)
                        .setInterpolator(new PathInterpolator(0.2f, 0f, 0f, 1f));
            }
            x += w + espacio;
            altoFila = Math.max(altoFila, h);
        }
        animar = false;
    }
}
