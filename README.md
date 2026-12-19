# League Profile Tool · Rust + Slint

Personaliza tu perfil de League of Legends y consulta tus compras desde una aplicación de escritorio en español para **Windows x64**. Este fork de [League Profile Tool de MManoah](https://github.com/MManoah/league-profile-tool) conserva las diez secciones originales y las implementa en Rust y Slint.

**[Descargar la versión 3.0.0 para Windows x64](https://github.com/Daves26/league-profile-tool/releases/download/v3.0.0/League-Profile-Tool-x64.zip)** · [Notas de la versión y SHA-256](https://github.com/Daves26/league-profile-tool/releases/tag/v3.0.0)

![Pantalla de inicio con Ahri y accesos rápidos a iconos, fondo y rango de chat](https://raw.githubusercontent.com/Daves26/league-profile-tool/master/docs/inicio.png)

## Uso

1. Descarga `League-Profile-Tool-x64.zip`, extrae la carpeta completa y abre **League Profile Tool.exe** dentro de **portable**. No necesitas instalar Rust, Node.js ni Electron.
2. Abre League of Legends e inicia sesión. La indicación «Cliente detectado» señala que la aplicación encontró el archivo de sesión local. La disponibilidad de cada operación depende del cliente.
3. Si sigue apareciendo «Esperando a League», abre Ayuda y créditos y revisa la carpeta. En `config/clientPath.txt` escribe la carpeta que contiene LeagueClient.exe, en una sola línea. Reinicia la herramienta.
4. Cambia de sección en la barra lateral. Seleccionar un icono o aspecto envía el cambio inmediatamente. El fondo se elige en dos pasos, primero el campeón y después el aspecto.

## Funciones

- **Inicio** muestra la versión instalada y enlaces al repositorio y al canal originales. «Última original» corresponde al proyecto de MManoah. Consulta las actualizaciones de este fork en [Releases](https://github.com/Daves26/league-profile-tool/releases).
- **Estado** guarda texto multilínea. Para borrar el mensaje envía el campo vacío.
- **Iconos chibi** incluye los 30 recursos locales del paquete original.
- **Otros iconos** permite buscar por título o ID. Son cambios temporales en el chat. Los nombres proceden de CommunityDragon y pueden estar en inglés.
- **Fondo de perfil** permite buscar campeones y escoger un aspecto. Algunas variantes del catálogo pueden carecer de miniatura.
- **Rango de chat** cambia la apariencia de la tarjeta de chat, con cola, rango y división. No modifica los puntos de clasificación.
- **Práctica** solicita una sala con el nombre elegido o «Practice Tool» si se deja en blanco.
- **Mis compras** obtiene los campeones en propiedad. Selecciona uno para ver sus aspectos y pulsa las cabeceras para ordenar por nombre o fecha. Se utiliza la hora local.
- **API local** admite GET, POST, PUT, PATCH y DELETE. Introduce solo la ruta, por ejemplo `/lol-summoner/v1/current-summoner`. El cuerpo JSON es opcional. Las solicitudes pueden modificar tu cuenta. Revisa la operación antes de enviarla.
- **Ayuda y créditos** muestra el directorio detectado y la información del proyecto.

## Datos y rendimiento

La aplicación consulta la sesión mediante el archivo local de League y limita el transporte autenticado a HTTPS en 127.0.0.1, sin proxy ni redirecciones. La excepción para el certificado local del cliente se limita a ese transporte. Los catálogos públicos se descargan por separado desde Data Dragon y CommunityDragon. La consulta de la versión original utiliza GitHub.

El ejecutable integra la interfaz, las ilustraciones y la colección chibi. Las descargas y la decodificación se ejecutan en segundo plano. Cada página muestra hasta 12 miniaturas o 5 aspectos. Los trabajos de páginas anteriores se descartan al navegar. La caché de recursos públicos se guarda en `%LOCALAPPDATA%\LeagueProfileTool\cache-v1`. La limpieza periódica empieza a partir de 80 MiB y retira primero los archivos más antiguos. Las compras y las respuestas de la API no se guardan en esa caché.

El cliente puede rechazar cambios o dejar de ofrecer operaciones de la versión original. Las pruebas de integración utilizan una sesión simulada y no certifican la compatibilidad con una cuenta real.

## Desarrollo

Para compilar en Windows x64 usa PowerShell 7, Rust estable para `x86_64-pc-windows-msvc`, las herramientas de compilación de C++ de Visual Studio y el SDK de Windows.

```powershell
git clone https://github.com/Daves26/league-profile-tool.git
Set-Location league-profile-tool
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked public_catalogs -- --ignored --nocapture
.\package.ps1
```

El script de empaquetado integra el runtime de C, genera la carpeta `portable`, recopila avisos de terceros y crea `League-Profile-Tool-x64.zip` y su archivo `.sha256`. El ZIP siempre incluye una configuración predeterminada.

La prueba de catálogos requiere Internet en el primer uso. Para ejecutar la prueba local completa con Python 3 y OpenSSL, usa `python tests/mock_lcu.py`. Para medir el proceso compilado, usa `.\tests\measure.ps1 -Seconds 32`. El tiempo de arranque se aproxima con WaitForInputIdle y la CPU se expresa como porcentaje del total de procesadores lógicos.

## Créditos

El código conserva la [licencia MIT](LICENSE) del proyecto original de MManoah. La interfaz utiliza [Slint](https://slint.dev/). La [ilustración de portada](assets/ahri-prompt.md) se creó con ImageGen para esta edición.

League of Legends y sus recursos gráficos pertenecen a Riot Games. Esta herramienta es independiente y no está respaldada por Riot Games.
