# Hoja de ruta de Layer

Layer mantiene una sola base de código para Arch Linux, Ubuntu y Windows.

## Prioridad actual: RC3 experimental
[RC3](https://github.com/Ranijuan/Layer/releases/tag/colaborador-rc3-20261230) incorpora código original del colaborador: tutorial, animaciones opcionales, icono progresivo, contraste, accesos y aviso de actualización. El CI y la instalación/apertura de Ubuntu en pantalla virtual pasaron; faltan pruebas de uso completo en equipos reales. Windows requiere firma pública antes de distribuir nuevas compilaciones.

## Qué sigue
1. **Estabilidad:** audio local y online autorizado, cola, seek, pausa/reapertura, un motor, resolución/DPI, instalación/actualización/desinstalación sin pérdida de datos.
2. **Biblioteca segura:** duplicados por contenido, revisión manual y papelera recuperable; rutas y listas seguras, escaneo incremental y formatos comprobados.
3. **Calidad:** metadatos y errores de red distinguibles, interfaz consistente, accesibilidad, precarga y consumo de memoria medidos.
4. **Mantenibilidad:** eliminar solamente código obsoleto comprobado, separar pruebas y documentación, refactorización gradual por dominios y una sola rama de integración.
5. **Funciones adicionales:** álbumes, personalización, controles del sistema y diagnóstico integrado después de estabilizar el núcleo.

Cada cambio debe tener aceptación comprobable, conservar datos y funciones existentes y dejar una evidencia clara de lo probado y lo que aún no se ha validado. Las versiones experimentales no sustituyen a la estable.
