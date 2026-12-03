# student_app — SmartCampus (billetera del estudiante)

Flutter (Android + Linux). Material 3, UI en español (Argentina), sin librería de
state management: `data/` (ApiClient, modelos, repositorio) + `ui/` (pantallas).

## Cómo correr

```bash
flutter pub get
# Linux (la API en http://localhost:8080 por defecto):
flutter run -d linux            # otra API: --dart-define=API_URL=http://host:8080
# Android (USB): redirigí el puerto de la API y corré
adb reverse tcp:8080 tcp:8080 && flutter run -d <device>
```

Usuarios de prueba: `ana@campus.edu` … / contraseña `campus123` (ver `db/init/02_seed.sql`).
Tests: `flutter test` · Análisis: `flutter analyze`.

## Paquetes (cada uno justificado)

| Paquete | Para qué |
|---|---|
| `http` | Cliente REST |
| `shared_preferences` | Guardar el token de sesión |
| `qr_flutter` | QR de la credencial digital (codifica el DNI) |
| `intl` | Formato de moneda ARS (es_AR) y fechas |

Android: permiso `INTERNET` y `usesCleartextTraffic="true"` **solo para desarrollo** (http local).
