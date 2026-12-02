package com.zykro.inicio;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

/**
 * Cómo acomodó el usuario «Mis apps»: apps sueltas (su actividad como texto) y carpetas, en orden.
 * Se guarda como JSON: ["pkg/actividad", {"nombre": "Carpeta", "apps": ["pkg/actividad", ...]}].
 */
class Orden {
    static final class Carpeta {
        String nombre;
        final List<String> apps = new ArrayList<>();

        Carpeta(String nombre) {
            this.nombre = nombre;
        }
    }

    /** Cada elemento es un {@code String} (una app) o una {@link Carpeta}. */
    final List<Object> elementos = new ArrayList<>();

    static Orden leer(String json) {
        Orden orden = new Orden();
        if (json == null) {
            return orden;
        }
        try {
            JSONArray lista = new JSONArray(json);
            for (int i = 0; i < lista.length(); i++) {
                Object e = lista.get(i);
                if (e instanceof String) {
                    orden.elementos.add(e);
                } else if (e instanceof JSONObject) {
                    JSONObject o = (JSONObject) e;
                    Carpeta c = new Carpeta(o.optString("nombre", "Carpeta"));
                    JSONArray apps = o.getJSONArray("apps");
                    for (int j = 0; j < apps.length(); j++) {
                        c.apps.add(apps.getString(j));
                    }
                    orden.elementos.add(c);
                }
            }
        } catch (JSONException e) {
            orden.elementos.clear();
        }
        return orden;
    }

    String aJson() {
        JSONArray lista = new JSONArray();
        try {
            for (Object e : elementos) {
                if (e instanceof Carpeta) {
                    Carpeta c = (Carpeta) e;
                    lista.put(new JSONObject().put("nombre", c.nombre).put("apps", new JSONArray(c.apps)));
                } else {
                    lista.put(e);
                }
            }
        } catch (JSONException e) {
            // Solo hay textos: no puede pasar.
        }
        return lista.toString();
    }

    /** Quita las apps que ya no están, agrega al final las nuevas y deshace las carpetas de una sola. */
    void conciliar(List<String> instaladas) {
        Set<String> faltan = new HashSet<>(instaladas);
        for (int i = elementos.size() - 1; i >= 0; i--) {
            Object e = elementos.get(i);
            if (e instanceof Carpeta) {
                Carpeta c = (Carpeta) e;
                c.apps.removeIf(a -> !faltan.remove(a));
                deshacerSiSobra(i);
            } else if (!faltan.remove(e)) {
                elementos.remove(i);
            }
        }
        for (String app : instaladas) {
            if (faltan.contains(app)) {
                elementos.add(app);
            }
        }
    }

    /** Una carpeta con una app (o ninguna) deja de serlo. */
    private void deshacerSiSobra(int i) {
        Carpeta c = (Carpeta) elementos.get(i);
        if (c.apps.size() == 1) {
            elementos.set(i, c.apps.get(0));
        } else if (c.apps.isEmpty()) {
            elementos.remove(i);
        }
    }

    void mover(Object elemento, int indice) {
        if (elementos.remove(elemento)) {
            elementos.add(Math.max(0, Math.min(indice, elementos.size())), elemento);
        }
    }

    /** Suelta la app encima de otra (se crea una carpeta) o encima de una carpeta (entra). */
    void juntar(String app, Object destino) {
        if (app.equals(destino) || !elementos.remove(app)) {
            return;
        }
        if (destino instanceof Carpeta) {
            ((Carpeta) destino).apps.add(app);
            return;
        }
        int i = elementos.indexOf(destino);
        if (i < 0) {
            elementos.add(app);
            return;
        }
        Carpeta c = new Carpeta("Carpeta");
        c.apps.add((String) destino);
        c.apps.add(app);
        elementos.set(i, c);
    }

    /** Saca la app de la carpeta y la deja justo después. */
    void sacar(Carpeta carpeta, String app) {
        int i = elementos.indexOf(carpeta);
        if (i < 0 || !carpeta.apps.remove(app)) {
            return;
        }
        elementos.add(i + 1, app);
        deshacerSiSobra(i);
    }

    void deshacer(Carpeta carpeta) {
        int i = elementos.indexOf(carpeta);
        if (i >= 0) {
            elementos.remove(i);
            elementos.addAll(i, carpeta.apps);
        }
    }
}
