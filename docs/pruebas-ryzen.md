# Pruebas en la laptop Ryzen

Notas de las pruebas hechas en un Ryzen 5 7520U (Radeon 610M) con CachyOS.

## Free Fire en la Radeon 610M con LXQt y X11 (2 de diciembre de 2026)

En el Ryzen 5 7520U con CachyOS, Free Fire parecía quedarse entre la actualización y el lobby.
Después de completar la descarga del juego, una captura tomada dentro de Android ya mostraba
el lobby limpio. En la ventana de ZYKRO aparecían líneas horizontales y la barra llegó a marcar
2 FPS. En una muestra del mismo lobby, SurfaceFlinger presentaba unos 45 FPS para la superficie
del juego. El registro del cliente indicaba que copiaba cada cuadro por CPU.

Para probar la presentación en X11, se compiló e instaló **solo en esta laptop** un cliente
que usa EGL en lugar de GLX. En el `Cargo.toml` local se habilitaron `x11` y `egl` en
`glutin-winit` y se dejó `eframe/x11` como opción de compilación (`x11-glx`). La razón fue
permitir que ZYKRO importe directamente en la GPU los búferes que produce Android. Se mantuvieron
el mismo controlador y la configuración de 1280 × 720 con objetivo de 120 FPS.

Tras reiniciar el cliente, el registro confirmó `importación DMA-BUF activa` en la Radeon 610M
y cero cuadros copiados por CPU. El lobby se veía completo y las líneas desaparecieron en las
capturas de la ventana. En tres lecturas la barra mostró 53, 54 y 42 FPS. Falta medir el campo
de entrenamiento con esta compilación. El cambio de compilación es local: instalar desde
`main` sigue usando la configuración publicada anteriormente.

## Después de estas pruebas

El cambio quedó en el repositorio: en X11 ZYKRO usa EGL (ver `zykro/Cargo.toml`). Para volver a GLX en
un equipo donde EGL no sirva: `cargo build --release --features x11-glx`. Falta medirlo en el campo de
entrenamiento.
