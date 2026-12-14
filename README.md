# ZYKRO (beta)

> **Versión beta:** ZYKRO sigue en desarrollo. No es compatible con todas las apps ni juegos y puede
> tener fallos. Antes de instalar, mira los [juegos probados](#juegos-probados) y los
> [requisitos](#requisitos).

Emulador de Android para jugar en Linux, hecho para KDE Plasma en Wayland. Corre Android 13 en un
contenedor [redroid](https://github.com/remote-android/redroid-doc) (código abierto), con traducción de
apps ARM y Google Play, y le pone una ventana propia: la imagen directo desde la GPU, sonido, mapeo de
teclas y puntería con el mouse. Todo lo que hay entre la ventana y Android
(el servidor de pantalla, toques y sonido) es de este repositorio.

## Qué tiene

- **Android propio:** Android 13 de redroid con la GPU de la laptop (Mesa 24), Houdini 14 para las
  apps ARM y ARM64 (con el parche de la pantalla negra de Free Fire), Google Play (MindTheGapps) y el
  servidor de ZYKRO, que pasa la pantalla, los toques y el sonido. Se presenta como un teléfono normal:
  compilación de usuario, sin depuración ni root (los antitrampas de los juegos lo revisan). ZYKRO crea
  el contenedor la primera vez que lo abres, en el idioma de la laptop.
- **Imagen sin comprimir y sin copias:** cada cuadro de Android llega como DMA-BUF y se dibuja directo
  desde la GPU. La ventana lleva su propio ritmo de cuadros con los avisos de KWin, para no sumar
  retraso.
- **Mapeo de teclas para juegos completo:** tocar el punto, toques
  repetidos, D-pad (con teclas para correr, velocidad, activación y zona muerta), apuntar y disparar,
  mirada libre, script, deslizar, zoom, D-pad y habilidad MOBA
  (lanzamiento rápido, automático o manual), rotar, desplazamiento de borde, desplazarse y rueda del
  mouse, cada uno con sus ajustes avanzados. Apuntar abre su propia ventana, «Ajustes de apuntar,
  desplazar y disparar», con: iniciar/detener y suspender, sensibilidad X e Y,
  «Ajustes» (los Tweaks), aceleración del mouse, punto de mira (estilo o imagen propia, tamaño, opacidad
  y color, y se arrastra), disparar con clic izquierdo, mirar alrededor y mostrar las teclas en
  pantalla. **Con mando:** cada tecla de cada control puede tener también un botón
  o una combinación del mando (como LB + X), el D-pad se mueve con un joystick (tan lejos como lo
  inclines) y la pestaña «Gamepad» de la puntería hace que el otro joystick gire la cámara con su
  propia sensibilidad y zona muerta. Mientras juegas un juego que usa el mando, el mando es de sus
  controles y no le llega a Android. Varios esquemas de controles por juego, que
  se importan, exportan y cambian desde el menú rápido. Lee los mapas de QtScrcpy. La
  inclinación no está: este Android no tiene sensores.
- **Puntería precisa:** el mouse se lee directo (evdev), con aceleración del mouse opcional (la curva
  de Windows), mirar alrededor y control de cuándo el dedo vuelve a empezar al salirse de la
  pantalla. Android no predice los toques (con los del mouse, la mira temblaba al frenar). `` ` ``
  suspende o activa la puntería.
- **Pantalla inteligente** (activada): en Free Fire la puntería
  se pausa sola al abrir la mochila, los ajustes o el mapa, y vuelve al regresar al combate; la tecla de
  la puntería manda sobre la detección. Reconoce los iconos de saltar, agacharse y tumbarse del HUD
  de fábrica, en entrenamiento y en partida. Con los botones movidos a otro sitio, en vehículo o en
  paracaídas está sin probar; se puede desactivar en los ajustes de la puntería.
- **Puntería como BlueStacks:** los toques le llegan a Android por una **pantalla táctil virtual**, como
  en BlueStacks, y el dedo de la cámara nunca se levanta al disparar: puede salir de la pantalla todo
  lo que haga falta al subir la mira para el tiro a la cabeza, sin techo. El instalador deja el
  permiso para que el escritorio de Linux no use esa pantalla; sin él, ZYKRO inyecta los toques.
- **Proteger el movimiento** (activado): si el dedo de la cámara sale de la pantalla por la izquierda
  sin disparar, vuelve a empezar en su punto, para que el juego no lo tome por el joystick.
- **Sonido** de Android y micrófono de la laptop para el chat de voz. En Configuración › Dispositivos
  se elige la entrada o se desactiva. La laptop captura mientras Android usa el micrófono.
- **Configuración por secciones**, solo con lo que de verdad funciona aquí:
  - *Rendimiento:* modos (perfil de energía, prioridad de Android y una velocidad mínima para la GPU
    Intel, que evita los tirones; en AMD, Ultra la deja al máximo; y en Rendimiento y Ultra, con el
    cargador conectado, sube el límite de energía de la CPU al máximo de la placa y al cerrar lo
    devuelve), núcleos para Android y FPS
    (hasta 240).
  - *Pantalla:* orientación, resolución y DPI (también personalizados), tamaño de la interfaz de
    ZYKRO y un cursor propio, grande y visible sobre cualquier juego.
  - *Gráficos:* Vulkan y OpenGL o solo OpenGL, y la GPU de Android (con dos).
  - *Juegos:* las apps que abren ZYKRO en pantalla completa.
  - *Dispositivos* y *Gamepad:* la salida de sonido, el micrófono y los mandos de la laptop (USB o Bluetooth)
    llegan a Android como mandos propios, con sus botones en su lugar y vibración.
  - *Preferencias:* sonido al tocar, Esc para salir de la pantalla completa, notificaciones de
    Android en el escritorio, accesos directos de las apps en el menú de la laptop y la carpeta de
    capturas.
  - *Teléfono:* el modelo que dice ser Android (Sony Xperia 1 V, Galaxy S23 Ultra, ROG Phone 7,
    OnePlus 11, Xiaomi 13 Pro, Pixel 7 Pro, con Android 13 y la huella de una versión real; y realme 14 5G, que solo cambia marca y
    modelo) y la
    operadora de telefonía.
  - *Atajos:* las teclas de cada acción (ocultar ZYKRO, captura, volumen, inicio, controles…).
  - *Datos del usuario:* limpieza del disco y respaldo y restauración de todo Android en un archivo.
  - *Avanzado* y *Acerca de:* las arquitecturas, ADB (se autoriza solo) y buscar actualizaciones.

  No están la cámara ni el micrófono (este Android no los tiene) ni la memoria (Android comparte la de
  la laptop).
- **Pantalla completa** con FPS y temperatura en una esquina; la ventana mantiene la proporción de la
  imagen al cambiar de tamaño. La pantalla de carga tiene un fondo animado con el hexágono de ZYKRO.
- **Pantalla de inicio propia**, compacta: buscador, tus apps y juegos, y
  una carpeta con las del sistema. Los iconos se mueven manteniéndolos presionados y, al soltar uno
  sobre otro, se crea una carpeta. Es la única pantalla de inicio: a otros launchers que se instalen
  se les desactiva esa función. Mantener presionado un espacio vacío abre los **fondos de
  pantalla**: doce fondos de ZYKRO, una imagen de tu computadora o una de la galería de Android
  (se recorta sola a la pantalla y respeta las fotos giradas del celular).
- **Ajustes de Android compactos** dentro de ZYKRO, con el botón «Ajustes» del panel de
  notificaciones: apps (abrir, detener, borrar caché o datos, desinstalar), idioma, letra,
  animaciones y almacenamiento.
- **Interfaz de Android compacta:** la app de Configuración, el centro de control, el panel de
  notificaciones y el de volumen vienen con letra, filas, botones y encabezados más chicos, para que
  quepan en una ventana de laptop. Sin barras de estado ni de navegación: las apps usan toda la imagen y
  los botones de Atrás, Inicio y Recientes están en la barra de ZYKRO.
- **Android más ligero:** ZYKRO quita las apps que no sirven en un emulador (protectores de pantalla,
  fondos animados, impresión, copias de seguridad, perfiles de empresa, NFC, MMS, calendario y lo que
  Google Play instala solo, como SafetyCore). Así corren unos 160 MB menos en segundo plano. Llamadas,
  Bluetooth, Wi-Fi, ubicación y cámara se quedan: los juegos los revisan para saber si corren en un
  emulador. Cuando la imagen declara Bluetooth deshabilitado, ZYKRO mantiene apagados el adaptador
  y la búsqueda BLE de Android para evitar que el servicio falle al arrancar sin su interfaz HCI;
  el Bluetooth de Linux y los mandos conectados a la laptop siguen funcionando.
  La lista está en `SOBRANTES` (`zykro/src/android.rs`); para devolver una app, sácala de
  ahí y corre `docker exec zykro-android cmd package install-existing <paquete>`.
- **Panel de notificaciones propio**, compacto como el de Android 4 y con el tema de ZYKRO: se baja
  arrastrando desde el borde de arriba de la imagen (Android no muestra barra de estado), la cubre entera y se sube arrastrándolo hacia arriba (o con Atrás o Esc).
  Interruptores (avión, no molestar, girar, captura, ajustes), volumen y las notificaciones en
  tarjetas, que se abren, se quitan o se borran todas. El panel moderno de Android sigue a un toque,
  para la música o responder mensajes.
- **Notificaciones emergentes con el tema de ZYKRO:** las que suenan aparecen arriba de la imagen
  unos segundos; se abren con un toque, se quitan con la X o se despachan arrastrándolas hacia
  arriba. Respetan «No molestar», y con la puntería activa solo se ven, sin quitarle el mouse al
  juego.
- **Extras:** selector de apps abiertas, capturas de pantalla, scroll con la rueda o el touchpad y
  temperatura de la CPU y la GPU en la barra de título.
- **Reiniciar:** el diálogo de cierre permite cancelar, cerrar o reiniciar ZYKRO y Android.
  Reiniciar conserva las apps, datos y configuración, y carga el ejecutable instalado más reciente.

## Juegos probados

Probados en una laptop con Intel i7-1185G7 y gráfica Iris Xe (diciembre de 2026). En otro equipo el
rendimiento puede cambiar (ver Requisitos), y que un juego funcione no garantiza que acepte la cuenta.

| Juego | Estado | Notas |
|---|---|---|
| Free Fire | Funciona | Campo de entrenamiento y partidas. En modo Battle Royale puede haber tirones. Con el teléfono «realme 14 5G» ofrece 120 FPS (ver abajo). |
| My Boy! (emulador de Game Boy Advance) | Funciona | 60 FPS con sonido y con mando conectado. El juego en red por Wi-Fi no funciona: Android ve una conexión por cable. |
| Among Us | Funciona | Antes dejaba la pantalla en negro: hacía caer el servicio de gráficos de Android. |
| Call of Duty: Mobile | No compatible | Se cierra solo durante la presentación. |

**Free Fire a 120 FPS:** en Configuración › Teléfono elige **realme 14 5G (RMX5070)** y en
Rendimiento pon **FPS máximos en 120**; después **desinstala y vuelve a instalar Free Fire** (borrar la
caché no bastó) y activa la opción en los ajustes del juego. En una Intel i7-1185G7 pasó de 60 a unos
114 FPS en entrenamiento, con el cargador puesto y la laptop más caliente. Cambiar el teléfono que
anuncia Android puede no gustarle a un juego: el riesgo para la cuenta es tuyo.

## Requisitos

- Linux **x86_64** con systemd y acceso a `sudo`. Probado con KDE Plasma 6 en Wayland, en CachyOS.
  El instalador reconoce CachyOS/Arch, Ubuntu/Debian y Fedora; la ejecución en otras distribuciones
  y escritorios todavía necesita pruebas en una laptop real.
- Un kernel con binder (`CONFIG_ANDROID_BINDERFS`), como el de CachyOS. Se carga automáticamente
  si está disponible; en Ubuntu el instalador intenta agregar el paquete de módulos del kernel
  actual si hace falta. Si el kernel no lo admite, hace falta arrancar uno compatible.
- La GPU:
  - **Intel:** probada (Iris Xe).
  - **AMD:** probada en una laptop Ryzen 5 7520U (Radeon 610M) con CachyOS.
  - **NVIDIA con su driver propietario:** ZYKRO todavía no puede mostrar la imagen.
- 8 GB de memoria o más. ZYKRO y las apps funcionan bien con 8 GB; los juegos pesados piden más
  equipo (ver abajo).
- Internet y unos 8 GB libres en el disco para las herramientas, la compilación y Android. Android descarga
  cerca de 1.1 GB la primera vez; las herramientas que falten se descargan aparte.

**Juegos pesados como Free Fire:** dependen sobre todo del procesador, porque el juego se traduce de
celular a la laptop. Medido en 720p: más de 100 FPS en una Intel i7-1185G7 con 32 GB, y menos de
30 FPS en una Ryzen 5 7520U con 8 GB (BlueStacks rinde parecido en esa laptop).

**El instalador prepara las dependencias:** compilador C, bibliotecas gráficas y de sonido, Rust
1.95 o superior, Docker y las utilidades de ZYKRO. Configura los grupos `docker` e `input` y los
permisos del ratón, los mandos y los modos de rendimiento (GPU y límite de energía), así que al jugar
ZYKRO no pide contraseña. Conserva PulseAudio o PipeWire si el escritorio ya tiene sonido; si no,
instala PipeWire. No necesitas Java ni el SDK de Android para instalar ZYKRO.

## Instalar

```bash
./instalar.sh
```

Ejecuta el instalador **con tu usuario, sin anteponer `sudo`**. Pide la contraseña cuando necesita
instalar paquetes o configurar el sistema. Puedes revisar lo que haría sin cambiar nada:

```bash
./instalar.sh --simular
```

La instalación completa detecta la distribución, instala solo los paquetes que faltan, comprueba
Rust y prepara los permisos. Si necesita Rust más reciente, lo obtiene con `rustup` para tu usuario,
sin cambiar tu toolchain predeterminado. Después compila ZYKRO, lo copia a `~/.local/bin`, crea su
ícono en el menú y prepara Android con `preparar-android.sh`:

1. Activa Docker si no está corriendo.
2. Monta los dispositivos `binder` en cada arranque (servicio `zykro-binderfs`); si tu kernel lo trae
   como módulo, también carga `binder_linux`.
3. Carga `uinput` en cada arranque.
4. Descarga Android 13 de redroid (unos 840 MB) y arma la imagen de ZYKRO con `imagen/construir.sh`:
   baja una vez Houdini 14 y MindTheGapps (unos 270 MB, verificados con su SHA-256) y les suma el
   servidor de ZYKRO.

El contenedor lo crea ZYKRO la primera vez que lo abres. No hace falta reiniciar ni cerrar sesión: si
se agregaron grupos, el instalador da además permiso directo a la sesión actual. Solo si eso no se
puede, el instalador lo avisa y hay que cerrar la sesión de Linux y volver a entrar.

Puedes volver a correrlo después de actualizar el repositorio. Con `--sin-android` omite la
preparación de Android; con `--sin-dependencias` usa las herramientas y permisos que ya hayas
preparado. El instalador no cambia el escritorio ni reemplaza el kernel.

Para copiar también nuestro mapeo de Free Fire (reemplaza el que tengas):

```bash
./instalar.sh --keymap
```

### Continuar las pruebas en la laptop con CachyOS y GNOME

Con ZYKRO cerrado, abre en Codex la copia del repositorio en la laptop Ryzen 5 7520U con 8 GB de
RAM. Desde esa carpeta, trae los cambios de `main` e instala el cliente y la imagen actualizados.

```bash
git pull --ff-only origin main && ./instalar.sh
```

El instalador selecciona Zenity en GNOME. Este comando conserva tus apps, datos y mapeos.

1. En el siguiente arranque, observa si el fondo verde fugaz vuelve a aparecer entre la carga y el
   inicio temático. Esta versión espera a que el launcher de ZYKRO dibuje su ventana.
2. Abre **Instalar APK** y comprueba que aparece el selector. Luego prueba asignar la tecla física
   sobre Tab (`|` en español latinoamericano) y eliminar un control con la × del editor.
3. Con la puntería activada, mantén la tecla de **Suspender** (Ctrl en el mapa de ejemplo). Comprueba
   que el cursor queda libre mientras la mantienes y vuelve a apuntar al soltarla.

En esta laptop, Free Fire fluctuaba entre 40 y 60 FPS en entrenamiento a 1280 × 720 y gráficos
bajos. SurfaceFlinger usa la Radeon con `radeonsi`. Queda por confirmar la ruta del cliente y dónde
cae la cadencia. En la próxima apertura, activa el registro desde una terminal.

```bash
ZYKRO_RITMO=1 "$HOME/.local/bin/zykro"
```

Guarda la línea `[video]` y unos segundos de `[ritmo] recepción` durante el tirón, junto con los
FPS de la barra de ZYKRO. Si la recepción sigue cerca de 60 y la barra baja a 40, revisa la cola y la
presentación en GNOME. Si también baja la recepción y hay cero copias por CPU, compara con la
cadencia del juego y de la captura en Android. ZYKRO configura Android a 60 FPS por defecto.

## Desinstalar

En ZYKRO: **Configuración › Datos del usuario › Desinstalar ZYKRO**. También se puede correr
`./desinstalar.sh` desde el repositorio. Quita el programa, sus accesos y Android; conserva tus apps,
partidas y ajustes salvo que marques borrarlos. No quita Docker ni otros paquetes.

## Qué hay en el repositorio

| Carpeta | Qué es |
| --- | --- |
| `zykro/` | El código de ZYKRO (Rust, eframe/egui). |
| `launcher/` | La pantalla de inicio de Android (Java, sin Gradle). `launcher/construir.sh` la compila con el SDK de Android; el APK ya compilado viene incluido y ZYKRO lo instala solo en Android. |
| `servidor/` | El servidor de ZYKRO dentro de Android (Java, corre con `app_process`): la pantalla como DMA-BUF, sin comprimir ni copiar; los toques y teclas; el sonido en un anillo de memoria compartida; la app al frente y si un juego abrió su cuadro de texto. Sus sockets solo aceptan a tu usuario de Linux (y los del micrófono, solo al audio de Android): ninguna app de Android puede usarlos. `servidor/construir.sh` lo compila con el SDK de Android; el `.jar` viene incluido. |
| `microfono/` | Puente entre el Audio HAL de Android 13 y el micrófono de la laptop. Los módulos x86 y x86_64 vienen compilados. `microfono/construir.sh` los recompila con GCC multilib y las bibliotecas Bionic de la imagen local. |
| `imagen/` | Arma la imagen de Android de ZYKRO (`imagen/construir.sh`): redroid 13 con Houdini 14 parcheado, Google Play, el servidor, las superposiciones y propiedades de un teléfono normal. Si la imagen cambia, ZYKRO recrea el contenedor con ella al abrirse (mismos datos). |
| `preparar-android.sh` | Deja listo Android: Docker, binder, uinput y la imagen. |
| `instalacion/sistema.sh` | Detecta la distribución, instala dependencias y configura Rust y los permisos. |
| `pruebas/instalador.py` | Pruebas del instalador con gestores de paquetes y órdenes privilegiadas simulados; se ejecutan con `python3 pruebas/instalador.py`. |
| `bin/teclado-android`, `src/teclado-fisico.c` | Crean un teclado "físico" vacío dentro de Android para que no muestre su teclado en pantalla; ZYKRO lo usa al arrancar. |
| `superposiciones/` | Superposiciones de recursos que adaptan la interfaz de Android a una ventana de laptop: `configuracion/` (la app de Configuración), `sistema/` (centro de control y notificaciones) y `marco/` (sin barras de estado ni de navegación). `superposiciones/construir.sh` las compila; los APK vienen incluidos. |
| `instalador/` | Instalador con ventana, **en desarrollo**: por ahora solo revisa el equipo y simula la instalación. |
| `desinstalar.sh` | Quita ZYKRO (también desde Configuración › Datos del usuario). |
| `config/keymap/` | Nuestro mapeo de teclas para Free Fire. |
| `desktop/` | Acceso directo e ícono de ZYKRO. |

No se incluye ningún binario de Houdini (Intel) ni Google: `imagen/construir.sh` baja Houdini
y Google Play de sus fuentes públicas.

## Avisos

- **Juegos con antitrampas:** Free Fire usa el antitrampas de Tencent (ACE), que revisa el teléfono.
  Este Android se presenta como un teléfono normal, sin root ni depuración, pero no hay garantía de que
  todos los juegos lo acepten. Una versión anterior de ZYKRO, con Android 9 de depuración, hizo que se
  suspendiera una cuenta al entrar a una partida. Antes de usar tu cuenta principal, pruébalo con una
  que no te importe perder. Usarlo puede ir contra los términos de cada juego: el riesgo es tuyo.
- **Houdini es de Intel:** es software propietario y no viene en este repositorio. `imagen/construir.sh`
  lo baja del repositorio público
  [supremegamers/vendor_intel_proprietary_houdini](https://github.com/supremegamers/vendor_intel_proprietary_houdini)
  (el mismo que usa Waydroid con waydroid_script) y le aplica el parche de Free Fire. El propio Houdini
  avisa al arrancar que su uso requiere una licencia de Intel. Las apps de Google (MindTheGapps)
  también son propietarias.

## Licencia

ZYKRO es software libre con licencia [MIT](LICENSE): puedes usarlo, copiarlo, modificarlo y
repartirlo como quieras, también dentro de otros proyectos, siempre que conserves el aviso de copyright
y la licencia. Se entrega tal cual, sin garantías.

La licencia cubre el código de este repositorio. Android, Google Play, Houdini y Free Fire
son de sus respectivos dueños.
