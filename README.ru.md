<div align="center">

# FLR v2 (`fabric-rs-sdk` + `cargo-fabric`)

**Универсальный слой совместимости и инструментарий сборки для разработки модов Minecraft Fabric на языке Rust — без Gradle, с генерацией JVM-байткода на чистом Rust и автоматической адаптацией под Intermediary и Mojmap.**

[![CI](https://github.com/MSDOS-N/FLR/actions/workflows/ci.yml/badge.svg)](https://github.com/MSDOS-N/FLR/actions/workflows/ci.yml)
[![crates.io: fabric-rs-sdk](https://img.shields.io/crates/v/fabric-rs-sdk.svg?label=fabric-rs-sdk)](https://crates.io/crates/fabric-rs-sdk)
[![crates.io: cargo-fabric](https://img.shields.io/crates/v/cargo-fabric.svg?label=cargo-fabric)](https://crates.io/crates/cargo-fabric)
[![docs.rs](https://docs.rs/fabric-rs-sdk/badge.svg)](https://docs.rs/fabric-rs-sdk)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

[English (README.md)](README.md) | Русский

</div>

---

## О проекте

**FLR v2** — это полноценный SDK и сборочная система для написания модов Minecraft (Fabric Loader + Fabric API) целиком на **Rust** (`edition = "2024"`).

Вместо поддержания громоздких Java-проектов, Gradle и тонны шаблонного JNI-кода, FLR v2 читает метаданные мода прямо из `Cargo.toml`, компилирует Rust-крейт в нативную библиотеку `cdylib` (`.so` / `.dll` / `.dylib`), извлекает встроенные секции метаданных `FLRMET02` и **синтезирует в `.jar` только те минимальные `.class`-обработчики, которые реально нужны моду** (при помощи генератора байткода на чистом Rust с расчётом `StackMapTable`).

Поддерживаются **любые версии Minecraft и Fabric**:
- **Необфусцированный Minecraft (`26.x+`)** — прямая индексация дескрипторов классов из JAR и генерация байткода Java 21, совместимого с JDK 21/25.
- **Обфусцированный Minecraft (`1.20.x–1.21.x`)** — автоматический разбор и слияние Mojmap + Tiny Intermediary маппингов, генерация `<mod_id>.refmap.json` для Mixin, ремаппинг Access Widener и упаковка **облегчённых zlib-сжатых маппингов (`fabric_rs_mappings.bin`)**, обрезанных строго под классы, используемые вашим модом.

---

## Архитектура

```mermaid
flowchart LR
    Cargo["Cargo.toml + код на Rust"] -->|"#[mod_init], #[mixin], #[subclass], bind_class!"| Macros["fabric-rs-macros"]
    SDK["MC + Fabric JAR / маппинги"] -->|"cargo fabric sync"| Index[".flr/sdk.flridx"]
    Index -->|"проверка типов и кодогенерация"| Macros
    Macros -->|"компиляция cdylib + секции FLRMET02"| Native["Нативы .so / .dll / .dylib"]
    Native -->|"tree_shaker + jvm_writer"| Jar["target/fabric/<mod>-<ver>.jar"]

    subgraph JarContents["Содержимое итогового .jar"]
        J1["dev/fabricrs/mod_<id>/FlrLoader.class и RustBootstrap.class"]
        J2["Опционально: NativeBridge / Mixin / Subclass .class"]
        J3["fabric.mod.json (+ mixins.json / refmap / accesswidener)"]
        J4["META-INF/natives/<os>-<arch>/*"]
        J5["Опционально: META-INF/flr-src/ (source fallback)"]
    end
```

Каждый мод изолирован в собственном JVM-пакете `dev/fabricrs/mod_<clean_id>/`, поэтому несколько Rust-модов никогда не конфликтуют по классам загрузчика, миксинам и сабклассам. Если в `.jar` нет бинарника под платформу игрока и включён `source_fallback`, `FlrRuntimeLoader` распакует `/META-INF/flr-src/`, запустит локальный `cargo build --release`, закеширует сборку в `.fabric-rs/cache/<mod_id>/<hash>/` и загрузит мод автоматически.

---

## Основные возможности

- **Без Gradle**: инициализация, индексация SDK, сборка, кросс-компиляция, инспекция и деплой выполняются через `cargo fabric`.
- **Манифест мода в `Cargo.toml`**: все поля `fabric.mod.json`, зависимости, целевые версии MC/Fabric, таргеты кросс-сборки и `source_fallback` настраиваются в `[package.metadata.fabric]`.
- **Полный API моддинга на Rust**: `JvmContext` с контролем локальных JNI-фреймов, RAII `GlobalObject` / `GlobalHandle`, реестры (`Block`, `Item`, `BlockEntity`, `SoundEvent`, вкладки креатива), `BlockState`, `ItemStack`, `Level` / `ServerLevel`, NBT (`CompoundTag`, `ListTag`), команды Brigadier, события Fabric через динамические `Proxy` (`NativeBridge`), сетевые пакеты C2S/S2C, data attachments / storage / permissions, а также клиентские рендереры, модели и кейбинды.
- **Нативные сабклассы и Mixin на Rust**:
  - `#[subclass(extends = "...", ...)]` + `#[override_method]` + `super_methods` позволяют наследоваться от Java-классов (`Block`, `BlockEntity`, `Item`, и т.д.) и вызывать `super.*` без написания Java-кода.
  - `#[mixin(target = "...", ...)]` с поддержкой `#[inject]`, `#[redirect]`, `#[modify_arg]`, `#[modify_variable]`, `#[modify_return_value]`, `#[wrap_operation]`, `#[accessor]`, `#[invoker]`, `CallbackInfo` и `CallbackInfoReturnable`.
  - `#[access_widener]` и `.accesswidener`-файлы с автоматическим переводом между `named`, `intermediary` и `official`.
- **Кодогенерация `bind_class!`**: генерация типизированных Rust-обёрток во время компиляции для любого класса Minecraft, Fabric API или стороннего мода из индекса `.flridx`.
- **Автогенерация Item Model Definitions**: для сборок под Minecraft `1.21.4+` / `26.3+` упаковщик сам создаёт `assets/<ns>/items/<stem>.json` по файлам из `assets/<ns>/models/item/<stem>.json`, если их нет явно.

---

## Структура крейтов

| Крейт | Пакет на `crates.io` | Имя Rust-библиотеки | Назначение |
| :--- | :--- | :--- | :--- |
| [`crates/fabric-rs`](crates/fabric-rs) | [`fabric-rs-sdk`](https://crates.io/crates/fabric-rs-sdk) | `fabric_rs` | Публичный SDK (`JvmContext`, `GlobalObject`, события, API-обёртки, защита от паник на FFI, реэкспорт макросов) |
| [`crates/cargo-fabric`](crates/cargo-fabric) | [`cargo-fabric`](https://crates.io/crates/cargo-fabric) | CLI-бинарник | Субкоманда Cargo (`sync`, `build`, `deploy`, `new`, `inspect`, `bindings`) |
| [`crates/fabric-rs-macros`](crates/fabric-rs-macros) | [`fabric-rs-macros`](https://crates.io/crates/fabric-rs-macros) | `fabric_rs_macros` | Процедурные макросы точек входа, Mixin, сабклассов, Access Widener, `bind_class!` и `id!` |
| [`crates/fabric-rs-codegen`](crates/fabric-rs-codegen) | [`fabric-rs-codegen`](https://crates.io/crates/fabric-rs-codegen) | `fabric_rs_codegen` | Генератор JVM `.class` (`StackMapTable`), индексатор SDK-JAR, генератор биндингов |
| [`crates/fabric-rs-core`](crates/fabric-rs-core) | [`fabric-rs-core`](https://crates.io/crates/fabric-rs-core) | `fabric_rs_core` | Дескрипторы, парсеры Tiny v1/v2 и Mojmap, ремаппер Access Widener, схема `Cargo.toml` и записи `FLRMET02` |

> **Примечание об имени пакета:** так как имя `fabric-rs` на `crates.io` уже занято сторонней библиотекой, пакет SDK публикуется под именем **`fabric-rs-sdk`**, но экспортирует библиотеку `[lib] name = "fabric_rs"`. В `Cargo.toml` указывайте `fabric-rs-sdk = "0.3"`, а в Rust-коде используйте `use fabric_rs::prelude::*;`.

---

## Быстрый старт

### 1. Установка `cargo-fabric`

Из `crates.io`:

```bash
cargo install cargo-fabric
```

Или из исходников:

```bash
git clone https://github.com/MSDOS-N/FLR.git
cd FLR
cargo install --path crates/cargo-fabric
```

*(Требуются Rust stable и JDK 21+; для локального запуска серверов Minecraft `26.3+` требуется JDK 25.)*

### 2. Создание нового мода

```bash
cargo fabric new my-mod --id my_mod --mc 26.3
cd my-mod
```

Созданный `Cargo.toml`:

```toml
[package]
name = "my-mod"
version = "0.1.0"
edition = "2024"

[lib]
crate-type = ["cdylib"]

[dependencies]
fabric-rs-sdk = "0.3"

[package.metadata.fabric]
id = "my_mod"
name = "My Rust Mod"
environment = "*"

[package.metadata.fabric.toolchain]
mc_version = "26.3"

[package.metadata.fabric.build]
source_fallback = "none"
```

### 3. Код мода (`src/lib.rs`)

```rust
use fabric_rs::prelude::*;

bind_class!("net.minecraft.SharedConstants" as McSharedConstants);

#[mod_init]
pub fn on_init(ctx: &mut JvmContext<'_>) -> Result<(), FabricError> {
    let gem = Registry::register_item(
        ctx,
        &id!("my_mod", "rust_gem"),
        ItemProperties::new().stacks_to(64).rarity(Rarity::Rare),
    )?;
    let gem_global = ctx.persist(&gem)?;

    CreativeModeTabEvents::modify_output(ctx, &CreativeTabs::ingredients(), move |c, out| {
        let item: Item<'_> = gem_global.borrow(c)?;
        out.accept_item(c, &item)?;
        Ok(())
    })?;

    ServerLifecycleEvents::on_server_started(ctx, |c, server| {
        let ver = server.get_server_version(c)?;
        println!("[my_mod] Запущено на Minecraft {}", ver);
        Ok(())
    })
}
```

### 4. Индексация, сборка, проверка и деплой

```bash
# Предварительная индексация Minecraft + Fabric API (выполняется и автоматически при build)
cargo fabric sync

# Релизная сборка .jar под текущую платформу
cargo fabric build --release

# Инспекция сгенерированных .class, нативных библиотек, source fallback и fabric.mod.json
cargo fabric inspect target/fabric/my_mod-0.1.0.jar

# Быстрый деплой на локальный сервер Fabric и/или в Prism Launcher
cargo fabric deploy --server /path/to/fabric-server --prism 26.3
```

---

## Документация (на английском)

| Документ | Содержание |
| :--- | :--- |
| [Getting Started](docs/getting-started.md) | Требования, команды CLI (`new`, `sync`, `build`, `watch`, `deploy`, `inspect`, `bindings`) и разбор `showcase-mod` |
| [Cargo Manifest Reference](docs/cargo-manifest.md) | Полный справочник `[package.metadata.fabric]`, автопоиск JAR, выбор Java bytecode версии |
| [Modding API Guide](docs/modding-api.md) | `JvmContext`, `GlobalObject`, точки входа, реестры, мир, NBT, команды Brigadier, события, сеть, клиент |
| [Mixins, Subclasses & `bind_class!`](docs/mixins-and-subclasses.md) | Mixin-инжекторы, типизированные параметры, валидация по `.flridx`, наследование Java-классов на Rust и Access Wideners |
| [Cross-Compilation & Fallback](docs/cross-compilation.md) | Мультиплатформенные fat JAR, статический CRT под Windows MSVC (`cargo-xwin`), `cargo-zigbuild`, `riscv64`, `source_fallback` |
| [Version Compatibility Matrix](docs/compatibility-matrix.md) | Матрица версий MC `1.20.1–26.3+` и снапшотов, `RenderHelpers`, безопасные заимствования `ctx.borrow()` |
| [Architecture Internals](docs/architecture.md) | Секции `FLRMET02`, генератор `.class` с `StackMapTable`, tree-shaking маппингов `FLRMAP02`, изоляция модов |
| [Publishing Guide](docs/publishing.md) | Порядок публикации 5 крейтов на `crates.io`, проверки перед релизом и публикация на GitHub |

---

## Пример мода

В репозитории есть готовый демонстрационный мод [`examples/showcase-mod`](examples/showcase-mod), тестирующий все ключевые подсистемы: `#[mod_init]`, `#[server_init]`, `#[client_init]`, `bind_class!`, `#[subclass]`, `#[mixin]`, регистрацию блоков/предметов, вкладки креатива, тик-события, NBT и команды Brigadier (`/flrtest`).

---

## Лицензия и контрибьюторам

Правила разработки, запуска JVM-тестов байткода и подготовки PR описаны в [CONTRIBUTING.md](CONTRIBUTING.md), история версий — в [CHANGELOG.md](CHANGELOG.md).

Распространяется по лицензии [MIT](LICENSE). Copyright © 2026 MSDOS_N.
