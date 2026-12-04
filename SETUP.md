# Cómo correr SmartCampus en otra PC

## 1. Requisitos (una sola vez)

- **Git**
- **Docker** con Compose
- **Rust** (instalado con `rustup`)
- **Node + pnpm**
- **Flutter 3.50+** (y el Android SDK si se va a usar un celular)

Librerías del sistema para Tauri (app del cajero) y Flutter desktop (app del alumno):

- **Arch / CachyOS**
  ```bash
  sudo pacman -S webkit2gtk-4.1 base-devel openssl librsvg libappindicator-gtk3 clang cmake ninja pkgconf gtk3
  ```
- **Ubuntu / Debian**
  ```bash
  sudo apt install libwebkit2gtk-4.1-dev build-essential libssl-dev librsvg2-dev libayatana-appindicator3-dev libxdo-dev clang cmake ninja-build pkg-config libgtk-3-dev
  ```
- **Windows:** Docker Desktop, Rust (MSVC) y WebView2 (viene incluido en Windows 11). La app del alumno se corre en Android, o con `flutter run -d windows` si se habilita esa plataforma.

## 2. Clonar el repo

```bash
git clone https://github.com/LucasIvanCardozo/smartcampus.git
cd smartcampus
```

Si el repo ya está clonado, alcanza con `git pull`.

## 3. Base de datos

```bash
docker compose up -d
```

PostgreSQL queda en el puerto **5433**. La primera vez se crean las tablas y se cargan los alumnos de prueba (contraseña `campus123`):

| Email | Caso |
|---|---|
| ana@campus.edu / bruno@campus.edu / carla@campus.edu | Saldo suficiente |
| diego@campus.edu | Saldo insuficiente |
| elena@campus.edu | Cuenta inactiva |

## 4. API del alumno (dejarla corriendo en una terminal)

```bash
cd api
cargo run          # escucha en http://localhost:8080
```

## 5. App del cajero (otra terminal)

```bash
cd cashier
pnpm install
pnpm tauri dev
```

## 6. App del alumno (otra terminal)

```bash
cd student_app
flutter pub get
flutter run -d linux                     # en la misma PC
```

En un celular Android:

```bash
# Por USB
adb reverse tcp:8080 tcp:8080
flutter run -d <id-del-dispositivo>

# Por WiFi (misma red que la PC donde corre la API)
flutter run -d <id-del-dispositivo> --dart-define=API_URL=http://<IP-de-la-PC>:8080
```

Los ids de los dispositivos se ven con `flutter devices`.

## 7. Datos de los escenarios (pestaña Métricas)

Los datos simulados no vienen en el repo. Para generarlos:

```bash
cd cashier/src-tauri
cargo run --bin simulate -- --scenario a
cargo run --bin simulate -- --scenario b
```

`cargo run --bin simulate -- --reset` borra solo los datos simulados.

## Notas

- **Orden de arranque:** primero la base de datos; la API y el cajero se conectan a ella.
- **Primera compilación:** la de Rust y Tauri tarda varios minutos. Las siguientes son rápidas.
- **Cajero en una PC distinta de la base:** definir la variable antes de `pnpm tauri dev`:
  ```bash
  export DATABASE_URL=postgres://smartcampus:smartcampus@<IP>:5433/smartcampus
  ```
- **Reiniciar la base de cero** (borra todos los datos):
  ```bash
  docker compose down -v && docker compose up -d
  ```
  Después hay que volver a correr el simulador.
- **Tests** (los dos primeros necesitan la base levantada):
  ```bash
  cd api && cargo test
  cd cashier/src-tauri && cargo test
  cd student_app && flutter test
  ```
