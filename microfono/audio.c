/*
 * Entrada de micrófono de ZYKRO para el Audio HAL de redroid 13.
 * Conecta las entradas PCM16 con la laptop y envía la salida primaria, que Android
 * usa para sonido y voz en MODE_IN_COMMUNICATION. Conserva la temporización del HAL.
 */
#include "hal.h"
#include <arpa/inet.h>
#include <dlfcn.h>
#include <errno.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <sys/un.h>
#include <time.h>
#include <unistd.h>

#define RUTA "/data/local/tmp/zykro/microfono.sock"
#define RUTA_SALIDA "/data/local/tmp/zykro/audio-primario.sock"
#ifdef __LP64__
#define ORIGINAL "/vendor/lib64/hw/audio.primary.silencio.so"
#define CARGA_INMEDIATA 2
#else
#define ORIGINAL "/vendor/lib/hw/audio.primary.silencio.so"
/* RTLD_NOW de Bionic LP32 es 0, distinto de glibc. */
#define CARGA_INMEDIATA 0
#endif
#define BLOQUE_MAXIMO 65536

struct entrada {
    struct audio_input *stream;
    ssize_t (*leer_original)(struct audio_input *, void *, size_t);
    int (*standby_original)(struct audio_stream *);
    pthread_mutex_t mutex;
    int socket;
    int64_t reintento;
    struct entrada *siguiente;
};

static pthread_mutex_t mutex_lista = PTHREAD_MUTEX_INITIALIZER;
static struct entrada *entradas;
static atomic_bool silenciado;
static int (*abrir_original)(struct audio_device *, int, uint32_t, void *, struct audio_input **, uint32_t, const char *, int);
static void (*cerrar_original)(struct audio_device *, struct audio_input *);

struct salida {
    struct audio_output *stream;
    ssize_t (*escribir_original)(struct audio_output *, const void *, size_t);
    int (*standby_original)(struct audio_stream *);
    pthread_mutex_t mutex;
    int socket;
    int64_t reintento;
    struct salida *siguiente;
};

static pthread_mutex_t mutex_salidas = PTHREAD_MUTEX_INITIALIZER;
static struct salida *salidas;
static int (*abrir_salida_original)(struct audio_device *, int, uint32_t, uint32_t, void *, struct audio_output **, const char *);
static void (*cerrar_salida_original)(struct audio_device *, struct audio_output *);

static int64_t ahora_ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (int64_t)t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

static void desconectar(struct entrada *e) {
    if (e->socket >= 0) {
        close(e->socket);
        e->socket = -1;
    }
}

/* El bloqueo de cada entrada se toma antes de soltar la lista para coordinar close/read. */
static struct entrada *buscar(struct audio_input *stream) {
    pthread_mutex_lock(&mutex_lista);
    struct entrada *e = entradas;
    while (e && e->stream != stream) {
        e = e->siguiente;
    }
    if (e) {
        pthread_mutex_lock(&e->mutex);
    }
    pthread_mutex_unlock(&mutex_lista);
    return e;
}

static bool enviar(int fd, const void *datos, size_t bytes) {
    const unsigned char *p = datos;
    while (bytes) {
        ssize_t n = send(fd, p, bytes, MSG_NOSIGNAL);
        if (n <= 0) {
            return false;
        }
        p += n;
        bytes -= (size_t)n;
    }
    return true;
}

static bool recibir(int fd, void *datos, size_t bytes) {
    unsigned char *p = datos;
    while (bytes) {
        ssize_t n = recv(fd, p, bytes, 0);
        if (n <= 0) {
            return false;
        }
        p += n;
        bytes -= (size_t)n;
    }
    return true;
}

static struct salida *buscar_salida(struct audio_output *stream) {
    pthread_mutex_lock(&mutex_salidas);
    struct salida *s = salidas;
    while (s && s->stream != stream) {
        s = s->siguiente;
    }
    if (s) {
        pthread_mutex_lock(&s->mutex);
    }
    pthread_mutex_unlock(&mutex_salidas);
    return s;
}

static void desconectar_salida(struct salida *s) {
    if (s->socket >= 0) {
        close(s->socket);
        s->socket = -1;
    }
}

static bool conectar_salida(struct salida *s) {
    struct audio_stream *stream = &s->stream->common;
    uint32_t mascara = stream->get_channels(stream);
    uint32_t canales = mascara == 1 || mascara == 0x80000001U ? 1
        : mascara == 3 || mascara == 0x80000003U ? 2 : 0;
    if (stream->get_format(stream) != 1 || canales == 0) {
        return false;
    }
    s->socket = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    if (s->socket < 0) {
        return false;
    }
    struct timeval espera = {.tv_sec = 0, .tv_usec = 40000};
    setsockopt(s->socket, SOL_SOCKET, SO_SNDTIMEO, &espera, sizeof(espera));
    int capacidad = 16384;
    setsockopt(s->socket, SOL_SOCKET, SO_SNDBUF, &capacidad, sizeof(capacidad));
    struct sockaddr_un ruta = {.sun_family = AF_UNIX, .sun_path = RUTA_SALIDA};
    uint32_t saludo[3] = {htonl(0x5a4f5554), htonl(stream->get_sample_rate(stream)), htonl(canales)};
    if (connect(s->socket, (struct sockaddr *)&ruta, sizeof(ruta)) != 0
        || !enviar(s->socket, saludo, sizeof(saludo))) {
        desconectar_salida(s);
        return false;
    }
    return true;
}

static ssize_t escribir_salida(struct audio_output *stream, const void *buffer, size_t bytes) {
    struct salida *s = buscar_salida(stream);
    if (!s) {
        return -ENODEV;
    }
    ssize_t escritos = s->escribir_original(stream, buffer, bytes);
    if (escritos > 0 && escritos <= BLOQUE_MAXIMO && (s->socket >= 0 || ahora_ms() >= s->reintento)) {
        uint32_t cantidad = htonl((uint32_t)escritos);
        if (!(s->socket >= 0 || conectar_salida(s))
            || !enviar(s->socket, &cantidad, sizeof(cantidad))
            || !enviar(s->socket, buffer, (size_t)escritos)) {
            desconectar_salida(s);
            s->reintento = ahora_ms() + 1000;
        }
    }
    pthread_mutex_unlock(&s->mutex);
    return escritos;
}

static int standby_salida(struct audio_stream *stream) {
    struct salida *s = buscar_salida((struct audio_output *)stream);
    if (!s) {
        return -ENODEV;
    }
    desconectar_salida(s);
    s->reintento = 0;
    int resultado = s->standby_original(stream);
    pthread_mutex_unlock(&s->mutex);
    return resultado;
}

static int abrir_salida(struct audio_device *dev, int handle, uint32_t devices, uint32_t flags,
                        void *config, struct audio_output **stream, const char *address) {
    int resultado = abrir_salida_original(dev, handle, devices, flags, config, stream, address);
    if (resultado != 0) {
        return resultado;
    }
    struct salida *s = calloc(1, sizeof(*s));
    if (!s) {
        cerrar_salida_original(dev, *stream);
        *stream = NULL;
        return -ENOMEM;
    }
    s->stream = *stream;
    s->socket = -1;
    s->escribir_original = (*stream)->write;
    s->standby_original = (*stream)->common.standby;
    pthread_mutex_init(&s->mutex, NULL);
    pthread_mutex_lock(&mutex_salidas);
    s->siguiente = salidas;
    salidas = s;
    (*stream)->write = escribir_salida;
    (*stream)->common.standby = standby_salida;
    pthread_mutex_unlock(&mutex_salidas);
    return 0;
}

static void cerrar_salida(struct audio_device *dev, struct audio_output *stream) {
    pthread_mutex_lock(&mutex_salidas);
    struct salida **sitio = &salidas;
    while (*sitio && (*sitio)->stream != stream) {
        sitio = &(*sitio)->siguiente;
    }
    struct salida *s = *sitio;
    if (s) {
        pthread_mutex_lock(&s->mutex);
        *sitio = s->siguiente;
    }
    pthread_mutex_unlock(&mutex_salidas);
    if (s) {
        desconectar_salida(s);
        stream->write = s->escribir_original;
        stream->common.standby = s->standby_original;
        pthread_mutex_unlock(&s->mutex);
        pthread_mutex_destroy(&s->mutex);
        free(s);
    }
    cerrar_salida_original(dev, stream);
}

static bool conectar(struct entrada *e) {
    struct audio_stream *s = &e->stream->common;
    uint32_t mascara = s->get_channels(s);
    uint32_t canales = mascara == 0x10 || mascara == 0x80000001U ? 1
        : mascara == 0x0c || mascara == 0x80000003U ? 2 : 0;
    if (s->get_format(s) != 1 || canales == 0 || canales > 2) {
        return false;
    }
    e->socket = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    if (e->socket < 0) {
        return false;
    }
    struct timeval espera = {.tv_sec = 0, .tv_usec = 200000};
    setsockopt(e->socket, SOL_SOCKET, SO_RCVTIMEO, &espera, sizeof(espera));
    setsockopt(e->socket, SOL_SOCKET, SO_SNDTIMEO, &espera, sizeof(espera));
    struct sockaddr_un ruta = {.sun_family = AF_UNIX, .sun_path = RUTA};
    if (connect(e->socket, (struct sockaddr *)&ruta, sizeof(ruta)) != 0) {
        desconectar(e);
        return false;
    }
    uint32_t saludo[3] = {htonl(0x5a4d4943), htonl(s->get_sample_rate(s)), htonl(canales)};
    char respuesta[4];
    if (!enviar(e->socket, saludo, sizeof(saludo)) || !recibir(e->socket, respuesta, sizeof(respuesta))
        || memcmp(respuesta, "OKAY", 4) != 0) {
        desconectar(e);
        return false;
    }
    return true;
}

static ssize_t leer(struct audio_input *stream, void *buffer, size_t bytes) {
    struct entrada *e = buscar(stream);
    if (!e) {
        return -ENODEV;
    }
    bool listo = false;
    if (atomic_load(&silenciado)) {
        desconectar(e);
    } else if (bytes <= BLOQUE_MAXIMO && (e->socket >= 0 || ahora_ms() >= e->reintento)) {
        if (e->socket >= 0 || conectar(e)) {
            uint32_t cantidad = htonl((uint32_t)bytes);
            listo = enviar(e->socket, &cantidad, sizeof(cantidad)) && recibir(e->socket, buffer, bytes);
        }
        if (!listo) {
            desconectar(e);
            e->reintento = ahora_ms() + 1000;
        }
    }
    /* La lectura original mantiene el ritmo de AudioFlinger cuando la laptop está desconectada. */
    ssize_t resultado = listo ? (ssize_t)bytes : e->leer_original(stream, buffer, bytes);
    pthread_mutex_unlock(&e->mutex);
    return resultado;
}

static int standby(struct audio_stream *stream) {
    struct entrada *e = buscar((struct audio_input *)stream);
    if (!e) {
        return -ENODEV;
    }
    desconectar(e);
    e->reintento = 0;
    int resultado = e->standby_original(stream);
    pthread_mutex_unlock(&e->mutex);
    return resultado;
}

static int abrir_entrada(struct audio_device *dev, int handle, uint32_t devices, void *config,
                        struct audio_input **stream, uint32_t flags, const char *address, int source) {
    int resultado = abrir_original(dev, handle, devices, config, stream, flags, address, source);
    if (resultado != 0) {
        return resultado;
    }
    struct entrada *e = calloc(1, sizeof(*e));
    if (!e) {
        cerrar_original(dev, *stream);
        *stream = NULL;
        return -ENOMEM;
    }
    e->stream = *stream;
    e->socket = -1;
    e->leer_original = (*stream)->read;
    e->standby_original = (*stream)->common.standby;
    pthread_mutex_init(&e->mutex, NULL);
    pthread_mutex_lock(&mutex_lista);
    e->siguiente = entradas;
    entradas = e;
    (*stream)->read = leer;
    (*stream)->common.standby = standby;
    pthread_mutex_unlock(&mutex_lista);
    return 0;
}

static void cerrar_entrada(struct audio_device *dev, struct audio_input *stream) {
    pthread_mutex_lock(&mutex_lista);
    struct entrada **sitio = &entradas;
    while (*sitio && (*sitio)->stream != stream) {
        sitio = &(*sitio)->siguiente;
    }
    struct entrada *e = *sitio;
    if (e) {
        pthread_mutex_lock(&e->mutex);
        *sitio = e->siguiente;
    }
    pthread_mutex_unlock(&mutex_lista);
    if (e) {
        desconectar(e);
        stream->read = e->leer_original;
        stream->common.standby = e->standby_original;
        pthread_mutex_unlock(&e->mutex);
        pthread_mutex_destroy(&e->mutex);
        free(e);
    }
    cerrar_original(dev, stream);
}

static int silenciar(struct audio_device *dev, bool silencio) {
    (void)dev;
    atomic_store(&silenciado, silencio);
    return 0;
}

static int silencio(const struct audio_device *dev, bool *valor) {
    (void)dev;
    *valor = atomic_load(&silenciado);
    return 0;
}

static int abrir(const struct hw_module *modulo, const char *nombre, struct hw_device **dispositivo) {
    (void)modulo;
    void *biblioteca = dlopen(ORIGINAL, CARGA_INMEDIATA);
    struct hw_module *original = biblioteca ? dlsym(biblioteca, "HMI") : NULL;
    if (!original || !original->methods) {
        return -ENODEV;
    }
    int resultado = original->methods->open(original, nombre, dispositivo);
    if (resultado != 0) {
        return resultado;
    }
    struct audio_device *dev = (struct audio_device *)*dispositivo;
    abrir_original = dev->open_input_stream;
    cerrar_original = dev->close_input_stream;
    dev->open_input_stream = abrir_entrada;
    dev->close_input_stream = cerrar_entrada;
    dev->set_mic_mute = silenciar;
    dev->get_mic_mute = silencio;
    abrir_salida_original = dev->open_output_stream;
    cerrar_salida_original = dev->close_output_stream;
    dev->open_output_stream = abrir_salida;
    dev->close_output_stream = cerrar_salida;
    return 0;
}

static struct hw_methods metodos = {.open = abrir};

__attribute__((visibility("default"))) struct hw_module HMI = {
    .tag = 0x48574d54,
    .module_api_version = 1,
    .hal_api_version = 0x100,
    .id = "audio",
    .name = "ZYKRO microphone",
    .author = "ZYKRO",
    .methods = &metodos,
};
