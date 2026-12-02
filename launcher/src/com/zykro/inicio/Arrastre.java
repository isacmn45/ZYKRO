package com.zykro.inicio;

import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.os.Handler;
import android.os.Looper;
import android.view.HapticFeedbackConstants;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewConfiguration;
import android.view.animation.PathInterpolator;
import android.widget.FrameLayout;
import android.widget.ImageView;

/**
 * Mantener presionado un ícono lo levanta. En «Mis apps» se mueve de lugar (los demás se hacen a un
 * lado) o se suelta encima de otro para juntarlos en una carpeta; dentro de una carpeta, soltarlo
 * fuera lo saca. Si se suelta sin moverlo, sale su menú.
 */
class Arrastre implements View.OnTouchListener {
    /** Cuánto hay que quedarse junto a un ícono antes de que se haga a un lado. */
    private static final long ESPERA_MOVER = 90;

    private final Inicio inicio;
    private final FrameLayout raiz;
    private final Handler principal = new Handler(Looper.getMainLooper());
    private final int margen;
    private final Runnable moverPendiente = this::moverAhora;

    private float ultimoX, ultimoY, inicialX, inicialY;
    private View vista;
    private ImageView sombra;
    /** La rejilla de «Mis apps», o {@code null} si se arrastra dentro de una carpeta. */
    private Mosaico mosaico;
    /** El panel de la carpeta abierta, si se arrastra desde ella. */
    private View panel;
    private final PathInterpolator suave = new PathInterpolator(0.2f, 0f, 0f, 1f);
    private boolean movido;
    private View destino;
    private int indicePendiente = -1;

    Arrastre(Inicio inicio, FrameLayout raiz) {
        this.inicio = inicio;
        this.raiz = raiz;
        this.margen = ViewConfiguration.get(inicio).getScaledTouchSlop();
    }

    boolean activo() {
        return vista != null;
    }

    /** Empieza al mantener presionado {@code v}. */
    boolean empezar(View v, Mosaico enMosaico, View enPanel) {
        cancelar();
        if (v.getWidth() <= 0 || v.getHeight() <= 0) {
            return false;
        }
        vista = v;
        mosaico = enMosaico;
        panel = enPanel;
        movido = false;
        inicialX = ultimoX;
        inicialY = ultimoY;
        v.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS);
        v.setPressed(false);
        v.getParent().requestDisallowInterceptTouchEvent(true);
        Bitmap imagen = Bitmap.createBitmap(v.getWidth(), v.getHeight(), Bitmap.Config.ARGB_8888);
        v.draw(new Canvas(imagen));
        sombra = new ImageView(inicio);
        sombra.setImageBitmap(imagen);
        sombra.setElevation(32);
        int[] donde = enRaiz(v);
        raiz.addView(sombra, new FrameLayout.LayoutParams(v.getWidth(), v.getHeight()));
        sombra.setTranslationX(donde[0]);
        sombra.setTranslationY(donde[1]);
        sombra.animate().scaleX(1.15f).scaleY(1.15f).setDuration(120);
        v.setAlpha(0.25f);
        return true;
    }

    @Override
    public boolean onTouch(View v, MotionEvent e) {
        ultimoX = e.getRawX();
        ultimoY = e.getRawY();
        if (v != vista) {
            return false;
        }
        int accion = e.getActionMasked();
        if (accion == MotionEvent.ACTION_MOVE) {
            seguir();
        } else if (accion == MotionEvent.ACTION_UP) {
            soltar();
        } else if (accion == MotionEvent.ACTION_CANCEL) {
            cancelar();
        }
        return true;
    }

    private void seguir() {
        if (!movido && Math.hypot(ultimoX - inicialX, ultimoY - inicialY) < margen) {
            return;
        }
        movido = true;
        int[] origen = new int[2];
        raiz.getLocationOnScreen(origen);
        sombra.setTranslationX(ultimoX - origen[0] - sombra.getWidth() / 2f);
        sombra.setTranslationY(ultimoY - origen[1] - sombra.getHeight() / 2f);
        if (mosaico == null) {
            return;
        }
        int[] base = new int[2];
        mosaico.getLocationOnScreen(base);
        float x = ultimoX - base[0], y = ultimoY - base[1];
        View encima = null;
        for (View hijo : mosaico.enOrden()) {
            if (hijo != vista && x >= hijo.getLeft() && x < hijo.getRight() && y >= hijo.getTop() && y < hijo.getBottom()) {
                encima = hijo;
                break;
            }
        }
        if (encima == null) {
            marcar(null);
            pedirMover(huecoEn(x, y));
            return;
        }
        // En el centro de otro ícono: juntarlos. En sus orillas: acomodar antes o después de él.
        float dentro = (x - encima.getLeft()) / encima.getWidth();
        if (dentro > 0.3f && dentro < 0.7f && inicio.puedenJuntarse(vista, encima)) {
            marcar(encima);
            pedirMover(-1);
            return;
        }
        marcar(null);
        pedirMover(destinoPara(mosaico.posicion(encima) + (dentro >= 0.5f ? 1 : 0)));
    }

    /** La posición a la que hay que mover el ícono para que quede antes de la que hoy es {@code a}. */
    private int destinoPara(int a) {
        int de = mosaico.posicion(vista);
        if (de < a) {
            a--;
        }
        // La carpeta del sistema se queda al final.
        a = Math.min(a, inicio.ultimaPosicion());
        return a == de ? -1 : a;
    }

    /** Sobre un espacio sin íconos: al final de esa fila (o de todo, si está más abajo). */
    private int huecoEn(float x, float y) {
        int despues = -1, filas = 0;
        for (View hijo : mosaico.enOrden()) {
            filas = Math.max(filas, hijo.getBottom());
            if (hijo != vista && y >= hijo.getTop() && y < hijo.getBottom() && x >= hijo.getRight()) {
                despues = mosaico.posicion(hijo) + 1;
            }
        }
        if (despues >= 0) {
            return destinoPara(despues);
        }
        return y >= filas ? destinoPara(mosaico.enOrden().size()) : -1;
    }

    private void pedirMover(int indice) {
        if (indice == indicePendiente) {
            return;
        }
        principal.removeCallbacks(moverPendiente);
        indicePendiente = indice;
        if (indice >= 0) {
            principal.postDelayed(moverPendiente, ESPERA_MOVER);
        }
    }

    private void moverAhora() {
        if (vista != null && mosaico != null && indicePendiente >= 0) {
            mosaico.mover(vista, indicePendiente);
        }
        indicePendiente = -1;
    }

    private void marcar(View nuevo) {
        if (destino == nuevo) {
            return;
        }
        if (destino != null) {
            destino.setPressed(false);
            destino.animate().scaleX(1f).scaleY(1f).setDuration(200).setInterpolator(suave);
        }
        destino = nuevo;
        if (destino != null) {
            // Se ilumina y crece: ahí se van a juntar.
            destino.setPressed(true);
            destino.animate().scaleX(1.18f).scaleY(1.18f).setDuration(200).setInterpolator(suave);
        }
    }

    private void soltar() {
        View v = vista;
        if (!movido) {
            cancelar();
            inicio.menuDe(v);
            return;
        }
        principal.removeCallbacks(moverPendiente);
        // Si se soltó antes de que los demás se hicieran a un lado, se acomoda ya.
        if (mosaico != null && destino == null) {
            moverAhora();
            // La rejilla todavía no se ha vuelto a dibujar: se espera para saber dónde cae.
            mosaico.post(this::caer);
            return;
        }
        indicePendiente = -1;
        if (mosaico == null) {
            int[] p = new int[2];
            panel.getLocationOnScreen(p);
            boolean fuera = ultimoX < p[0] || ultimoX > p[0] + panel.getWidth() || ultimoY < p[1] || ultimoY > p[1] + panel.getHeight();
            cancelar();
            if (fuera) {
                inicio.sacarDeCarpeta(v);
            }
            return;
        }
        caer();
    }

    /** El ícono levantado baja a su sitio (o se mete en el de destino). */
    private void caer() {
        View v = vista;
        if (v == null || sombra == null || mosaico == null) {
            return;
        }
        View junto = destino;
        View sitio = junto != null ? junto : v;
        // Donde queda en la rejilla, no donde se ve ahora (puede estar deslizándose o crecido).
        int[] rejilla = enRaiz(mosaico);
        int[] donde = {rejilla[0] + sitio.getLeft(), rejilla[1] + sitio.getTop()};
        float escala = junto != null ? 0.3f : 1f;
        ImageView s = sombra;
        // Que el arrastre ya no responda mientras el ícono cae en su sitio.
        sombra = null;
        vista = null;
        destino = null;
        int indice = mosaico.posicion(v);
        s.animate().translationX(donde[0]).translationY(donde[1]).scaleX(escala).scaleY(escala)
                .alpha(junto != null ? 0f : 1f)
                .setDuration(junto != null ? 260 : 220).setInterpolator(suave)
                .withEndAction(() -> {
                    raiz.removeView(s);
                    v.setAlpha(1f);
                    if (junto != null) {
                        junto.setPressed(false);
                        inicio.juntar(v, junto);
                    } else {
                        inicio.acomodar(v, indice);
                    }
                });
    }

    /** Termina sin cambiar nada. */
    void cancelar() {
        principal.removeCallbacks(moverPendiente);
        indicePendiente = -1;
        marcar(null);
        if (sombra != null) {
            raiz.removeView(sombra);
            sombra = null;
        }
        if (vista != null) {
            vista.setAlpha(1f);
            vista = null;
        }
    }

    private int[] enRaiz(View v) {
        int[] a = new int[2], b = new int[2];
        v.getLocationOnScreen(a);
        raiz.getLocationOnScreen(b);
        return new int[] {a[0] - b[0], a[1] - b[1]};
    }
}
