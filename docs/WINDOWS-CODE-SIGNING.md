# Firma Authenticode de Layer para Windows

## Estado
Layer 0.5.1 se distribuyó sin firma Authenticode: el ejecutable de prueba del ZIP publicado tiene el directorio de certificados PE vacío. Windows Defender SmartScreen puede mostrar un aviso de aplicación desconocida. Una firma de código pública y comprobable ayuda a establecer reputación, pero no garantiza que desaparezca instantáneamente el mensaje. No desactivar SmartScreen ni pedir que se instalen certificados raíz privados.

## Ruta gratuita para código abierto (pendiente de aprobación)
Se propone [SignPath Foundation](https://signpath.org/) para el repositorio MIT de Layer. Revisar [condiciones](https://signpath.org/terms) y [integración GitHub](https://docs.signpath.io/trusted-build-systems/github). Debe aceptarse la solicitud de proyecto, que exige reputación verificable, revisión de cambios, MFA, aprobación manual de cada firma y trazabilidad de código fuente. El certificado será de la Fundación si acepta, no uno autoemitido.

1. El propietario solicita admisión desde https://signpath.org/ y confirma el código de conducta. No afirmar patrocinio ni firma hasta tener aprobación.
2. Tras aprobación, configurar el conector GitHub solo para este repositorio y el proyecto, política de firma pública, y configuración de artefacto ZIP con únicamente el fichero propio `layer.exe`. No firmar binarios de terceros (mpv, FFmpeg, Deno, yt-dlp); conservar sus firmas/licencias originales.
3. Configurar secreto **SIGNPATH_API_TOKEN** (token del servicio con permisos mínimos) y variables **SIGNPATH_ORGANIZATION_ID**, **SIGNPATH_PROJECT_SLUG**, **SIGNPATH_SIGNING_POLICY_SLUG**, **SIGNPATH_ARTIFACT_CONFIGURATION_SLUG** y **SIGNPATH_EXPECTED_PUBLISHER** (subject exacto aprobado del certificado público). Activar **SIGNPATH_ENABLED=true** solo cuando la firma de producción esté autorizada. Nunca publicar el token ni pedirlo por chat.
4. Publicar política real de firma, responsables y privacidad de Layer/servicios online, conforme a términos de SignPath, cuando se confirme la aprobación. El propietario debe aprobar cada firma.
5. Ejecutar primero el workflow manual en entorno controlado. Verificar metadata Producto Layer, versión, firma válida, sello de tiempo y editor esperado. El pipeline propuesto detiene un release tag de Windows si no hay configuración de producción. Los builds manuales no firmados quedan identificados como laboratorio y nunca como estables.
6. El ejecutable firmado se inserta **antes** de generar ambos ZIP y sus SHA256. Verificar nuevamente el ejecutable extraído del ZIP, controles de reproducción y actualizador, y comparar el SHA del artefacto. Probar descarga real en Windows 10/11 con seguridad activada.
7. Si SmartScreen sigue avisando pese a firma válida, documentar reputación y enviar el archivo a revisión oficial de Microsoft con aprobación del responsable. No prometer cero alertas.

Referencias oficiales:
- https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation
- https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options
- https://docs.signpath.io/trusted-build-systems/github

**No se ha emitido certificado ni ejecutado la firma todavía.** Este cambio prepara el CI y deja el gate explícito; no cambia la publicación estable hasta que se revise y se complete la inscripción.
