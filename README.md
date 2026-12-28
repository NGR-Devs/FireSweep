# FireSweep

![Licencia](https://img.shields.io/badge/Licencia-GPL--3.0-blue.svg)
![Plataforma](https://img.shields.io/badge/Plataforma-Windows%2011-0078D6.svg)
![Tauri](https://img.shields.io/badge/Tauri-v2-FFC131.svg)
![Rust](https://img.shields.io/badge/Backend-Rust-CE422B.svg)
![React](https://img.shields.io/badge/Frontend-React%20%2B%20TypeScript-61DAFB.svg)

**FireSweep** es una aplicación de escritorio de código abierto para **Windows 11** diseñada para limpiar, diagnosticar, optimizar, desbloquear, flashear e instalar aplicaciones (sideload) en tablets **Amazon Fire** sin pelear con la consola `CMD`, rutas `C:\adb` ni errores de drivers USB.

---

## Características principales

- **Interfaz nativa Windows 11 con Mica/Acrylic y Cursor Spotlight:** con componentes `SpotlightCard` / `SpotlightButton`.
- **Gestión automática de `platform-tools`:** Descarga, verifica con SHA-256 y almacena `adb.exe` y `fastboot.exe` (junto con sus DLL) dentro de `%LOCALAPPDATA%\FireSweep\bin`.
- **Perfiles extensibles en JSON:** Sin modelos ni paquetes hardcodeados en Rust. Soporta sincronización opcional desde GitHub.
- **Consola en vivo colapsable (Terminal Drawer):** Muestra cada comando `adb` / `fastboot` ejecutado y su salida real, con copia al portapapeles y exportación de reporte de diagnóstico.
- **6 módulos completos:**
  1. **Dashboard e Inspector:** Propiedades `getprop`, recomendación exacta de ROM/exploit y atajos de reinicio.
  2. **Doctor de Conexión y Drivers:** Escaneo PnP/USB (`VID_1949`, `VID_0E8D`, `VID_18D1`), detección de cable solo de carga, asistente MTP/PTP + huella RSA, reinicio ADB e instalador UAC del Google USB Driver oficial (`pnputil`).
  3. **Limpiador, Anuncios y Bloatware:** Eliminación de anuncios (`com.amazon.kindle.kso`), cambio seguro de launcher (impide deshabilitar Fire Launcher si no hay alternativa), presets, búsqueda en `pm list packages`, elevación root temporal opcional y respaldo/restauración JSON.
  4. **Root Temporal (`wacown`) y Desbloqueo (`amonet`):** Automatización no interactiva de `wacown` sin quedar atrapado en `raspite:/ #`, verificaciones previas obligatorias y ejecución asistida de `unlock.ps1`.
  5. **Flasheador Guiado (TWRP → LineageOS):** Transición segura hacia **Reboot > Bootloader** (advirtiendo evitar `fastbootd`), flasheo secuencial de `dtbo.img`, `recovery.img` y `vendor_boot.img`, y asistente ADB Sideload con aviso del comportamiento normal al 47% (`status 0`).
  6. **Tienda de Sideload:** Auto-descarga desde GitHub Releases API / F-Droid API con confirmación de versión y tamaño, más soporte **Drag & Drop** para APKs/ZIPs locales (F-Droid, Aurora Store, Brave, NewPipe, microG, ReVanced Manager, Lawnchair, Fossify Launcher).

---

## Capturas de pantalla

| Panel e Inspector | Doctor de Conexión y Drivers |
| :---: | :---: |
| ![Dashboard e Inspector](docs/screenshots/01-dashboard.png) | ![Doctor de Drivers](docs/screenshots/02-driver-doctor.png) |

| Limpiador, Anuncios y Bloatware | Root Temporal (`wacown`) y Desbloqueo (`amonet`) |
| :---: | :---: |
| ![Limpiador y Bloatware](docs/screenshots/03-debloater.png) | ![Root y Desbloqueo](docs/screenshots/04-root-unlock.png) |

| Flasheador Guiado (TWRP → LineageOS) | Tienda de Sideload |
| :---: | :---: |
| ![Flasheador Guiado](docs/screenshots/05-flasher.png) | ![Tienda de Sideload](docs/screenshots/06-sideload-store.png) |

---

## Arquitectura

```mermaid
flowchart LR
    UI["React + TypeScript + Tailwind v4\n(Windows 11 Mica + Cursor Spotlight)"]
    IPC["Tauri v2 IPC & Events\n(firesweep://log, progress)"]
    RUST["Backend Rust (Tokio)"]
    BIN["%LOCALAPPDATA%/FireSweep/bin\n(adb.exe / fastboot.exe)"]
    PROF["profiles/*.json\n(devices, bloatware, apps)"]
    WIN["Windows 11 Win32 / PnP\n(Get-CimInstance, pnputil UAC)"]
    DEV["Amazon Fire Tablet\n(ADB / Recovery / Fastboot / Sideload)"]

    UI <--> IPC
    IPC <--> RUST
    RUST --> BIN
    RUST --> PROF
    RUST --> WIN
    BIN <--> DEV
```

---

## Dispositivos Amazon Fire compatibles

| Modelo | Generación | Codename | Modelos (`ro.product.model`) | Fire OS / Android | Nivel de soporte |
| --- | --- | --- | --- | --- | --- |
| Fire HD 8 / HD 8 Plus | 12th Gen (2022/2024) | `raspite` | `KFRAWI`, `KFRAPWI` | Fire OS 8 / Android 11 | **Completo** (Debloat, `wacown`, `amonet-raspite`, TWRP, LineageOS 24.0) |
| Fire HD 10 | 13th Gen (2023) | `tungsten` | `KFTUWI` | Fire OS 8 / Android 11 | **Parcial** (Debloat, anuncios, launcher, sideload, drivers, `wacown` modular) |
| Fire Max 11 | 13th Gen (2023) | `sunstone` | `KFSNWI` | Fire OS 8 / Android 11 | **Parcial** (Debloat, anuncios, launcher, sideload, drivers, `wacown` modular) |
| Fire 7 | 12th Gen (2022) | `quartz` | `KFQUWI` | Fire OS 8 / Android 11 | **Parcial** (Debloat, anuncios, launcher, sideload, drivers, `wacown` modular) |
| Fire HD 8 | 8th Gen (2018) | `karnak` | `KFKAWI` | Fire OS 6 / 7 | **Básico** (Debloat ADB, bloqueo OTA, sideload, drivers) |
| Fire HD 8 / HD 8 Plus | 10th Gen (2020) | `onyx` | `KFONWI` | Fire OS 7 | **Básico** (Debloat ADB, bloqueo OTA, sideload, drivers) |
| Fire HD 10 | 9th Gen (2019) | `maverick` | `KFMAWI` | Fire OS 7 | **Básico** (Debloat ADB, bloqueo OTA, sideload, drivers) |
| Fire 7 | 9th Gen (2019) | `mustang` | `KFMUWI` | Fire OS 7 | **Básico** (Debloat ADB, bloqueo OTA, sideload, drivers) |
| Fire HD 10 / HD 10 Plus | 11th Gen (2021) | `trona` | `KFTRWI`, `KFTRPWI` | Fire OS 7 | **Básico** (Debloat ADB, bloqueo OTA, sideload, drivers) |
| Cualquier otro Android / Fire | — | `generic` | Auto | Auto | **Genérico** (`getprop`, debloat ADB, drivers y sideload automáticos) |

---

## Guía rápida de uso

1. Descarga el instalador NSIS (`.exe`) o la versión portable (`.zip`) desde la sección **Releases** de GitHub (junto con `SHA256SUMS.txt`).
2. Ejecuta **FireSweep**. En la barra superior verás si `platform-tools` ya está cacheado; de lo contrario pulsa **Descargar** y FireSweep instalará `adb.exe` y `fastboot.exe` automáticamente.
3. En tu tablet Fire activa **Opciones de desarrollador** (pulsa 7 veces sobre el número de compilación) y habilita **Depuración USB**.
4. Conecta la tablet con un cable USB de datos. Si aparece **Sin autorizar**, acepta la huella RSA en la pantalla de la tablet.
5. Usa los módulos laterales según tu objetivo: limpiar anuncios/bloatware, instalar apps vía Sideload, activar `wacown`, ejecutar `amonet-raspite` o flashear LineageOS.

---

## Solución de problemas comunes

### `adb devices` sale vacío
- Abre el módulo **Doctor de Drivers** y ejecuta el escaneo USB.
- Si no aparece ningún dispositivo `VID_1949`, `VID_0E8D` o `VID_18D1`, el cable probablemente es **solo de carga** o el puerto USB falla. Prueba otro cable corto y un puerto trasero del PC.
- Si Windows sí detecta la tablet pero ADB sigue vacío, cambia el modo USB en la tablet a **Transferencia de archivos (MTP)** o **PTP**, acepta el cuadro **Permitir depuración USB** y pulsa **Reiniciar servidor ADB**.

### La tablet no aparece en `fastboot devices` (`Hacked Fastboot`)
- Cuando entras en bootloader/hacked fastboot, Windows 11 suele mostrar un dispositivo `Android` desconocido con triángulo amarillo.
- En **Doctor de Drivers**, pulsa **Instalar Google USB Driver** (solicitará elevación UAC solo para ejecutar `pnputil /add-driver ... /install`).
- Si Windows Update ofrece controladores opcionales de MediaTek/Android, usa el acceso directo integrado a **Actualizaciones opcionales**.

### ADB Sideload se detiene al 47% con `status 0`
- Es el comportamiento **completamente normal** de `adb sideload` en TWRP y LineageOS Recovery cuando la transferencia alcanza `Total xfer: 1.00x`. Revisa la pantalla de la tablet para confirmar la finalización.

### Aviso de firma al instalar microG o MindTheGapps
- En LineageOS Recovery, al hacer sideload de complementos no firmados por LineageOS aparecerá **Signature verification failed**. Toca **Yes** para continuar.

---

## Añadir nuevos dispositivos en `profiles/devices.json`

No necesitas recompilar FireSweep para agregar un nuevo modelo. Edita `profiles/devices.json` (o envíanos un Pull Request) añadiendo un objeto dentro de `"devices"`:

```json
{
  "codename": "nuevo_codename",
  "models": ["KFXXXX"],
  "name": "Fire Modelo (Gen, Año)",
  "generation": "XXth Gen",
  "fire_os": "Fire OS 8",
  "android_version": "11",
  "soc": "MediaTek MTXXXX",
  "kernel_series": "5.x / 6.x",
  "support_tier": "basic",
  "capabilities": {
    "adb_debloat": true,
    "ad_removal": true,
    "launcher_swap": true,
    "ota_block": true,
    "sideload_store": true,
    "driver_doctor": true,
    "wacown_temp_root": false,
    "bootloader_unlock": false,
    "custom_recovery": false,
    "custom_rom": false
  },
  "exploit_info": {
    "temp_root_name": null,
    "temp_root_url": null,
    "unlock_name": null,
    "unlock_url": null,
    "min_battery_percent": 50,
    "notes": "Notas de soporte para este modelo."
  },
  "rom_recommendations": {
    "primary_rom": null,
    "recovery_name": null,
    "partitions": [],
    "requires_gapps_choice": false,
    "download_hint": "Recomendacion de descarga."
  }
}
```

También puedes colocar perfiles personalizados en `%LOCALAPPDATA%\FireSweep\profiles\` para probar cambios localmente.

---

## Compilación local (Windows 11)

### Requisitos previos
- Node.js 22 LTS
- Rust stable (`rustup`)
- Microsoft C++ Build Tools (Desktop development with C++)
- WebView2 Runtime (incluido por defecto en Windows 11)

### Pasos
```powershell
git clone https://github.com/NGR-Devs/FireSweep.git
cd FireSweep
npm install
npm run build
npx tauri build
```

El instalador NSIS (`.exe`) se generará en `src-tauri/target/release/bundle/nsis/`.

---

## Aviso legal y de seguridad

> **Importante:** Desbloquear el bootloader, obtener root temporal o flashear particiones (`dtbo`, `recovery`, `vendor_boot`) conlleva riesgos reales de pérdida de datos, anulación de garantía o bloqueo del dispositivo (*soft/hard brick*). Realiza siempre copias de seguridad, verifica que la batería supere el 50 % y **no desconectes el cable USB** durante procesos críticos. FireSweep es una herramienta independiente de código abierto y no está afiliada ni respaldada por Amazon.com, Inc.

FireSweep **no redistribuye** binarios propietarios de exploits (`wacown`, `amonet`) ni ROMs; únicamente automatiza los flujos sobre archivos aportados localmente por el usuario o descargados desde sus fuentes oficiales.

---

## Licencia

Este proyecto se distribuye bajo la licencia **GNU General Public License v3.0 (GPL-3.0)**. Consulta el archivo [LICENSE](./LICENSE) para leer el texto íntegro oficial.
