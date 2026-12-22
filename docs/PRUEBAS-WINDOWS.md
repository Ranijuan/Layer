# Layer para Windows · Pruebas de la versión 0.4.0

**Candidata local E5 · 22 de diciembre de 2026 · Pendiente de publicación.**

**Resultado.** Se validaron 1.000 de 1.000 descargas reales en Arch. En Windows 10 se recuperaron 1.000 de 1.000 muestras controladas y se comprobó el orden de 100 canciones en línea. La reproducción local, las portadas y la restauración de la cola pasaron en Windows 10.

**Decisión recomendada.** Mantener la etiqueta experimental. «Liar» arrancó después de una espera larga y «The Fall» recibió una solicitud de verificación de YouTube. La misma pista funcionó desde el MP3 local. Falta validar el paquete de publicación en Windows 10 y 11 y repetir la prueba de red.

[Descargar el detalle por pista](pruebas-windows/lote-ncs.csv) · [Consultar las salidas de las pruebas](pruebas-windows/salidas.txt)

El objetivo es que una persona pueda extraer una carpeta en Windows, abrir Layer y escuchar música local y en línea sin instalar herramientas aparte. Se probaron los cambios locales sobre la revisión `84e1450`. La VM usa Windows 10 x64, compilación 19045.2965, 8 GiB de RAM y gráficos virtuales QXL. No se ha probado Windows 11.

## Qué archivo se probó

| Archivo | Identificación |
| --- | --- |
| Layer-Windows-x64-E5-prueba.zip | 263.323.895 bytes, 176 entradas, ninguna con error de CRC. [Comprobación del ZIP](pruebas-windows/paquete.png) |
| SHA-256 del ZIP | `65d28911c5d931fa5e4327438f4b846fb4ca593b49b9123886ad5a83a5230b46` |
| SHA-256 de [Layer/layer.exe](pruebas-windows/ejecutable.png) | `86946d3852dab615bf0bb85f8f68e5ff420e413f4f460e8d24cad0f41e467f83` |

El ejecutable se compiló en Arch para `x86_64-pc-windows-gnu` en modo release con optimización 1. El ZIP se armó y se extrajo en la VM, en una carpeta llamada «Música candidata». El hash coincidió en ambos equipos. El programa se abrió con solo las rutas del sistema en el PATH. El paquete de prueba no incluye música ni los simuladores usados para inyectar fallos. La compilación de GitHub Actions tendrá que validarse otra vez.

## Qué demostró cada prueba

| Prueba | Entorno | Resultado y alcance |
| --- | --- | --- |
| Pruebas automáticas de la candidata | Windows 10 | [63 aprobadas, 0 fallidas](pruebas-windows/rc-tests-zip2-small.png). 5 de la biblioteca y 58 de la aplicación. Las 7 pruebas de integración de red se ejecutaron por separado en Arch. |
| Lote de prueba en la VM | Windows 10 | La primera pasada detectó cinco fallos provocados. Se recuperaron los cinco y se verificaron 1.000 archivos con contenido distinto. |
| Descarga de la lista pública | Motor de Layer en Arch | 1.000 archivos completos, 1.000 ID únicos y 1.000 huellas SHA-256 distintas. Se verificaron las 1.000 duraciones. |
| Pruebas automáticas y de integración | Arch | 65 automáticas y 7 de integración aprobadas. La descarga de una miniatura agotó su espera. El vídeo y el audio guardados pasaron su validación. |
| Abrir una biblioteca de 1.000 entradas | Windows 10 | [La interfaz mostró 1.000 pistas](pruebas-windows/biblioteca.png). Son muestras MP3 generadas de un segundo. |
| Cargar la cola «NCS 100» | Windows 10 | Se añadieron 100 enlaces únicos mediante una cola guardada. En una segunda prueba se cargaron [sobre la biblioteca de 1.000 muestras](pruebas-windows/cola-100.png). |
| Cerrar y reabrir Layer | Windows 10 | El ensayo inicial conservó una pista local y 100 enlaces. La candidata final conservó las dos pistas locales, los 100 enlaces y el índice seleccionado. |
| Reproducción local | Windows 10 | «Liar» avanzó de 0:00 a 0:21. La salida de audio WASAPI informó estéreo a 48 kHz. |
| En línea | Windows 10 | «Liar» alcanzó 0:17 en una ejecución inicial. En una prueba posterior, dos de tres pistas terminaron antes de reproducir audio. «Six Stars» arrancó a los 10,807 s y se comprobó el avance hasta 2,009 s. Las 100 posiciones de la cola se validaron por ID, sin reproducir las 100 pistas completas. |
| Descarga de audio real | Windows 10 | El motor guardó «The Fall» y «Six Stars» en una carpeta con espacios. [FFprobe leyó 153,205 s y 295,613 s](pruebas-windows/duraciones.png), frente a 154 y 296 s del catálogo. El primer tema necesitó un reintento. Dos consultas posteriores fallaron al leer los metadatos. |
| Importar la lista pública | Motor de Layer en Arch | El importador leyó 1.000 entradas en 9,06 s y avisó del límite. La lista original es más extensa. |
| Inyectar fallos en 1.000 entradas | Motor de Layer en Arch | Antes se anunció 100 % con 994 archivos útiles. Tras el cambio se contaron 995 y se identificaron los cinco fallos provocados. |
| Persistencia y mezcla | Motor de Layer en Arch | Se verificaron 100 posiciones y 1.000 mezclas. También se ensayaron colas de 0, 1, 99, 101, 999, 1.000, 1.001 y 10.000 entradas, con repeticiones por encima de 1.000. |

### Prueba de uso de la candidata en Windows 10

1. Abrir la carpeta extraída, reproducir «Six Stars» y añadir el conjunto de [100 canciones en línea](pruebas-windows/rc-online-plus.png) con «The Fall» aún en la cola. La pista local siguió avanzando.
2. Seleccionar [«Liar» en línea](pruebas-windows/rc-liar-status3.png). La conexión tardó cerca de medio minuto en esta ejecución. El [reloj llegó a 0:20](pruebas-windows/liar-20s.png). Se midió la reproducción mediante el reloj y los procesos, sin evaluar la fidelidad acústica.
3. Pulsar la carátula de [«The Fall» local](pruebas-windows/rc-local-success.png) mientras se muestra la portada de «Liar». El reloj avanzó [hasta 0:19](pruebas-windows/local-19s.png). mpv mantuvo el mismo PID 5380 desde el [inicio local](pruebas-windows/rc-proc-local-small.png) hasta la [vuelta desde internet](pruebas-windows/rc-proc-local2-small.png). Se observaron 59.008, 70.732 y 66.576 KB de memoria de mpv. El pico de memoria queda por medir.
4. Añadir de nuevo la cola y elegir «The Fall» en línea. Se mostró [la petición de verificación](pruebas-windows/rc-yt-verify2-small.png) y la posición quedó en el índice 3, con 98 temas por venir. [Cerrar Layer](pruebas-windows/salida.png) terminó ambos procesos. [Al reabrir](pruebas-windows/reapertura.png) se confirmó la [misma posición](pruebas-windows/cola-restaurada.png) y el mismo orden de los 100 enlaces dentro de 102 entradas. [Registro de las cuatro comprobaciones](pruebas-windows/cola.jsonl).

### Carga y recuperación en Windows 10

El motor de descarga de Layer se compiló para Windows y se ejecutó en un directorio de prueba con tilde y espacios. Se sustituyó la respuesta de la fuente por 1.000 MP3 de un segundo, todos con contenido distinto. Se mantuvieron cuatro descargas simultáneas, la validación con el ffprobe del paquete, las operaciones de disco y los reintentos del motor. Los tiempos miden esta simulación local.

| Pasada | Tiempo | Nuevas | Existentes | Con error | MP3 distintos en disco |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1. Inyectar los fallos de W04 | 248,73 s | 995 | 0 | 5 | 995 |
| 2. Habilitar las cinco respuestas que fallaron | 1,73 s | 5 | 995 | 0 | 1.000 |
| 3. Volver a ejecutar sin cambios | 0,44 s | 0 | 1.000 | 0 | 1.000 |

Se compararon los bytes de los archivos. [Salida de las tres pasadas](pruebas-windows/lote-windows.png). Se abrió [esta biblioteca de 1.000 pistas](pruebas-windows/resultado-1000.png) en el ZIP extraído y se añadió [la cola de 100 enlaces](pruebas-windows/cola-final.png). El [control de orden](pruebas-windows/cola-final.json) devolvió 100 entradas únicas, en orden, sin reproducción automática.

### Cómo interpretar el lote público

**1.000 archivos válidos de 1.000.** Los MP3 suman 8.430.067.828 bytes y 70 h 51 min 48 s. La mayor diferencia absoluta frente al catálogo fue de 0,999 s. El [CSV de comprobación](pruebas-windows/lote-ncs.csv) contiene el orden del lote, ID de YouTube, pertenencia a la cola de 100, duración, diferencia, tamaño, códec, resultado de decodificación y SHA-256. No contiene audio.

La última reanudación encontró 761 archivos y completó los otros 239. «Vienna» se recuperó después de un fallo temporal de DNS y «DISTODD» tras un HTTP 403. La segunda consulta al lote fijo se hizo con la enumeración guardada y las nuevas descargas deshabilitadas en la prueba. El motor reconoció los 1.000 nombres en 0,033 s. Ese tiempo excluye la red y la auditoría de audio.

Se fijaron al inicio las primeras 1.000 entradas con identificadores distintos de [las publicaciones de NoCopyrightSounds](https://www.youtube.com/playlist?list=UU_aEa8K-EOJ3D6gOs7HcyNg). El orden de YouTube puede cambiar. Hay canciones, mezclas largas y remezclas. La muestra de 100 contiene las primeras 100 entradas del mismo corte.

El lote usó `download_any` de [src/lib.rs](../src/lib.rs), cuatro trabajadores y una biblioteca de prueba. Se limitó la enumeración al corte guardado y se registraron los errores por ID. La primera parte se ejecutó con el motor anterior. Los reintentos posteriores incorporaron la verificación de salida. La prueba independiente comprueba el ID en la etiqueta del MP3, su duración frente al catálogo con tolerancia de dos segundos cuando hay referencia, el códec y la decodificación completa con FFmpeg. Solo cuenta la última comprobación de cada archivo presente. La prueba de carga en la VM y el lote real en Arch se miden por separado.

## Fallos reproducidos y correcciones

### W01 · El reproductor se queda en 0:00

1. Abrir una copia aislada de `layer.exe` en el escritorio con las herramientas únicamente en la carpeta del ZIP extraído.
2. Seleccionar un MP3 válido. La carátula puede aparecer aunque falte el proceso de audio.
3. Verificar la ruta del proceso y ejecutar el MP3 directamente en la copia empaquetada de mpv.

Se encontraron dos problemas independientes. El ejecutable del escritorio no tenía su carpeta `bin`. Además, el mpv del paquete dependía de [vulkan-1.dll, ausente en esta VM](pruebas-windows/sin-vulkan.png). El código de salida fue `-1073741515`, equivalente a [STATUS_DLL_NOT_FOUND de Microsoft](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-erref/596a1078-e883-4972-9bbc-49e60bebca55). Se confirmó la importación con la tabla de dependencias del ejecutable.

**Corrección.** El paquete conserva las herramientas junto a Layer e incluye el cargador x64 de [LunarG](https://vulkan.lunarg.com/sdk/home/) con su licencia y verificación SHA-256. En el escritorio se recomienda crear un acceso directo. En la VM se conectó el directorio de herramientas ya existente.

**Prueba que debe pasar.** El tiempo avanza, hay un único motor de audio de Layer y se puede pausar, reanudar y cambiar de pista.

### W02 · El motor termina una pista pero queda abierto

Dos procesos de prueba independientes de mpv se quedaron abiertos al finalizar el audio. El registro mostró inicialización gráfica en una prueba de solo audio. Para reproducirlo, comparar la ejecución del reproductor por defecto con el modo `cplayer`.

**Corrección.** [engine.rs](../src/bin/layer/engine.rs) evita la ventana de vídeo de mpv en Windows. Layer conserva su propio control de la imagen. La [prueba de empaquetado](../.github/workflows/release-windows.yml) reproduce un tono breve con salida nula y exige que el proceso termine. En la VM el ensayo terminó con código 0 en 1,42 s. Esta comprobación no demuestra que haya sonido en los altavoces.

### W03 · Saltos y demoras en línea

**Caso de reproducción.** Poner «Liar», «The Fall» y «Six Stars» en ese orden. Observar la pista actual, el número de siguientes y si el reloj empieza a avanzar. «The Fall» devolvió HTTP 403 con la herramienta original. La misma consulta avisó que no encontró un entorno de JavaScript.

**Aislamiento.** La descarga directa de «The Fall» con Deno 2.9.9 terminó con código 0 y 4.677.363 bytes. La primera consulta de versión del ejecutable autónomo de yt-dlp tardó 12,77 s. La distribución extraída de la misma versión tardó 7,09 s y 1,83 s en otra ejecución. Son observaciones individuales en una VM bajo carga. La reproducción directa de prueba llegó al audio a los 15,36 s.

**Corrección.** Se incluye Deno junto a yt-dlp, como indica [la documentación de yt-dlp](https://github.com/yt-dlp/yt-dlp/wiki/EJS). Se mantiene la carpeta `_internal` de la distribución extraída. En Windows [mixer.rs](../src/bin/layer/mixer.rs) inicia el método normal para evitar cancelar la primera petición a los diez segundos. Un error de red o de disponibilidad del proveedor sigue siendo posible.

### W04 · El porcentaje llega a 100 aunque falte audio

Se provocaron diez errores transitorios, dos permanentes, una salida de éxito sin archivo, un archivo de cero bytes y una salida parcial. También se incluyeron dos vídeos distintos con el mismo título. El motor anterior anunció 996 nuevas, una existente y tres errores. Solo se encontraron 994 MP3 con contenido.

**Corrección.** La descarga obtiene la ruta final, comprueba el códec con ffprobe y cuenta los aciertos. Si dos ID comparten título en el mismo lote, conserva ambas rutas. Los fallos incluyen el ID para poder repetirlos. [downloads.rs](../src/bin/layer/downloads.rs) conserva el resumen. La repetición hizo 1.015 intentos, recuperó los diez transitorios y devolvió 995 de 1.000, con cinco errores reales.

### W05 · Un reinicio deja archivos a medias

Durante los cortes se registraron errores temporales de resolución de nombres. En un reinicio se encontraron 320 archivos con extensión MP3, pero solo 318 pasaron el control. Había una conversión incompleta de «Citadel» y un temporal de cero bytes de «Firestarter». Se apartaron de la biblioteca de prueba antes de reanudar.

**Reproducción controlada en Arch.** Interrumpir el proceso de prueba mientras FFmpeg convierte dos pistas en una ruta con espacios y tilde. En la primera corrección se ocultaron los temporales, pero yt-dlp reutilizó los MP3 truncados al reanudar y confirmó el éxito.

| ID | Tema | Catálogo | Primer intento tras el corte | Tras corregir |
| --- | --- | ---: | ---: | ---: |
| UwnPty7oCq4 | Citadel | 208 s | 13,814 s | 207,041 s |
| LChh173XXk0 | Firestarter | 173 s | 8,074 s | 172,048 s |

**Corrección.** Cada intento usa una carpeta nueva bajo `.layer-partial`. El MP3 aparece en la biblioteca solo cuando la conversión terminó y ffprobe confirmó el códec y una duración positiva. Si la fuente da una duración, se admite una diferencia de hasta dos segundos. El nuevo corte dejó cero pistas visibles y dos temporales aislados. Tras reanudar se guardaron dos pistas y una tercera pasada contó dos existentes y cero descargas. Los temporales abandonados pueden ocupar espacio. Esta medida no repara por sí sola MP3 dañados que ya estaban en la raíz.

### W06 · La VM solo usaba un procesador

Windows reconocía un procesador aunque se habían asignado cuatro. La configuración tenía cuatro sockets de un núcleo. Tras guardar el XML anterior, se configuró un socket con cuatro núcleos y se reinició la VM. Windows confirmó cuatro procesadores lógicos. Este cambio es específico de la VM de prueba y no constituye un requisito de Layer.

### W07 · YouTube solicita verificación y la cola sigue avanzando

1. Abrir una cola de 100 pistas, seleccionar la primera y observar el reloj y la cantidad de siguientes.
2. En el ensayo controlado, una herramienta de prueba devolvió el mismo aviso de verificación que se vio en el registro de mpv con «The Fall». Esta herramienta se mantuvo fuera del paquete.
3. Comprobar la posición al superar el tiempo de espera de 48 segundos y tras volver a abrir Layer.

**Resultado.** [El aviso simulado](pruebas-windows/pausa.png) y [la petición real en «Liar»](pruebas-windows/pausa-real.png) dejaron la posición en 0, las otras 99 pistas pendientes y los 100 ID en el orden original. Se corrigió también el mensaje «Conectando» que quedaba en la barra.

**Cambio.** El motor distingue una petición de verificación o un límite de solicitudes de una pista individual no disponible. La cola se pausa y permite continuar manualmente. Layer no puede garantizar el acceso a YouTube. Falta comprobar el aviso de límite HTTP 429 de extremo a extremo. No se guardan URL de reproducción temporales ni credenciales en el informe.

### W08 · Cierre al pasar de una portada en línea a una canción local

1. Con la imagen de «Liar» visible en Inicio, abrir la portada de «The Fall» en Añadido recientemente.
2. Revisar `layer-log.txt` junto al ejecutable. El fallo se reprodujo con una respuesta real y una simulada.

```text
Error in Queue::submit: Validation Error
Texture with 'egui_texid_Managed(2)' label has been destroyed
```

**Causa y cambio.** El clic quitaba la última referencia a una imagen que todavía necesitaba la tarjeta gráfica para dibujar ese cuadro. [La captura del error](pruebas-windows/cierre.png) permite reconocer el fallo aunque cambie el identificador de la textura. [aur.rs](../src/bin/layer/aur.rs) mantiene la referencia hasta la siguiente actualización. Una prueba automática comprueba que la textura sobrevive al dibujo y se libera en el cuadro siguiente. En Windows, después del cambio, «The Fall» llegó a 0:28 y «Six Stars» avanzó también. En la copia de diagnóstico se vio un fondo negro, investigado en W09.

### W09 · Fondo negro incluso después de recuperar FFmpeg

1. Abrir dos pistas con portada en un entorno de prueba sin FFmpeg. Cerrar y abrir el mismo perfil con el paquete completo.
2. Comparar el resultado de ffprobe con las marcas de la carpeta de portadas de Layer. [Ambos MP3 contenían imagen MJPEG y ambos figuraban sin portada](pruebas-windows/cache-anterior.png).

**Cambio.** La versión anterior guardaba un fallo de lectura como una ausencia permanente. Se descartan las marcas antiguas sin borrar la caché. Solo se recuerda la ausencia cuando ffprobe confirma que el archivo contiene exclusivamente audio. Al cambiar el archivo se vuelve a comprobar. Mientras falta la imagen se usa la vista con información de la canción.

**Repetición.** En el mismo perfil se pasó de [fondo negro](pruebas-windows/antes-portada.png) a [dos carátulas visibles en Inicio](pruebas-windows/portadas.png) y se comprobaron los fondos de [«The Fall»](pruebas-windows/the-fall.png) y [«Six Stars»](pruebas-windows/six-stars.png). El recorte de la imagen al llenar el fondo sigue siendo visible.

### W10 · Pruebas que dependían del equipo de compilación

La primera ejecución de las pruebas de Windows devolvió una pista en vez de tres. La prueba intentaba abrir `queue.rs` en la carpeta de código fuente del equipo que compiló el programa. Ahora usa un archivo presente en la VM y conserva las comprobaciones de repeticiones y rutas inválidas. Las pruebas de reproducción usan el canal de comunicación de cada sistema.

En otra ejecución fallaron dos pruebas de vídeo al faltar FFmpeg al lado de los binarios de prueba. Se repitieron con las herramientas del ZIP y pasaron. El [flujo de GitHub](../.github/workflows/release-windows.yml) comprueba la estructura después de extraer, arranca yt-dlp y usa las herramientas extraídas al ejecutar las pruebas antes de publicar. El flujo aún no se ejecutó en GitHub.

## Verificación de una versión candidata

Probar desde un perfil de Windows de prueba con el ZIP exacto de la versión. No mezclar la prueba con la biblioteca personal. Ejecutar PowerShell desde la raíz extraída.

```powershell
$env:NUMBER_OF_PROCESSORS
Get-FileHash .\layer.exe -Algorithm SHA256
Get-ChildItem .\bin | Select-Object Name, Length
.\bin\yt-dlp.exe --version
.\bin\deno.exe --version
.\bin\ffprobe.exe -version
.\bin\ffmpeg.exe -version
Start-Process .\layer.exe
```

Después de abrir una pista local y añadir 100 entradas en línea, guardar la cola, cerrar la aplicación y repetir esta consulta antes y después de reabrir.

```powershell
$ruta = Join-Path $env:LOCALAPPDATA 'Layer\layer-cola-actual.json'
$cola = Get-Content -Raw -Encoding UTF8 $ruta | ConvertFrom-Json
$ids = @($cola.tracks | ForEach-Object { $_.youtube } | Where-Object { $_ })
$ids.Count
($ids | Sort-Object -Unique | Measure-Object).Count
$ids -join ','
Get-Process layer,mpv -ErrorAction SilentlyContinue | Select-Object Name,Id,Path,WorkingSet64
```

Los dos recuentos deben dar 100 y la secuencia debe coincidir. La cola de esta prueba usa 100 ID distintos de forma deliberada. Una cola de uso normal sí admite repetidos.

## Antes de publicar

- [x] Guardar los resultados por pista y comprobar el orden de los 100 enlaces en Windows.
- [x] Volver a cargar la biblioteca de 1.000 muestras tras resolver los fallos provocados.
- [ ] Construir el ZIP desde la revisión que se vaya a publicar y registrar su SHA-256.
- [ ] Probar ese mismo ZIP en Windows 10 y 11 sin herramientas externas en el PATH.
- [ ] Repetir las pruebas W01 a W05, incluidas la desconexión y la reanudación.
- [x] Probar una ruta con espacios y tildes, el paso local → en línea → local y la salida completa de Layer en la candidata local.
- [ ] Repetir el caso «The Fall» en línea cuando el proveedor permita la reproducción. Medir varios arranques en frío y en caliente.
- [ ] Revisar las licencias de redistribución y los avisos de las herramientas incluidas antes de publicar el ejecutable.
- [ ] Revisar los resultados y adjuntar solo pruebas sin datos personales, música, credenciales ni enlaces temporales.

Claude y Gemini aportaron ideas para el diagnóstico. Las cifras provienen de ejecuciones, archivos y capturas de prueba.
