# Architecture Internals

FLR v2 separates **compile-time SDK indexing & macro expansion**, **pure-Rust JVM bytecode synthesis**, and **minimal runtime JNI bridging** so Rust mods run natively inside Fabric Loader without Gradle or reflection-heavy shims.

---

## End-to-End Pipeline

```mermaid
flowchart TB
    subgraph Phase1["1. SDK Indexing (cargo fabric sync)"]
        Jars["MC JAR + Fabric Loader + Fabric API (+ Mojmap/Tiny)"] -->|"class_reader.rs"| Index[".flr/sdk.flridx"]
    end

    subgraph Phase2["2. Rust Compilation (rustc + fabric-rs-macros)"]
        UserCode["Mod Crate (#[mod_init], #[mixin], #[subclass], bind_class!)"] --> Macros["Macro Expansion"]
        Index -->|"type/signature check"| Macros
        Macros -->|"JNI extern fns + FLRMET02 statics"| Bin["cdylib (.so / .dll / .dylib)"]
    end

    subgraph Phase3["3. Tree-Shaking & JAR Synthesis (cargo-fabric)"]
        Bin -->|"tree_shaker.rs"| Meta["Extracted FLRMET02 Records + Binary Symbol Scan"]
        Meta -->|"bootstrap_gen / mixin_gen / subclass_gen"| Bytecode["Only Required .class Files (StackMapTable)"]
        Meta -->|"intermediary only"| MapBin["fabric_rs_mappings.bin (FLRMAP02 + zlib)"]
        Bytecode --> Packager["Final Mod .jar"]
        Bin --> Packager
        MapBin --> Packager
    end
```

---

## 1. Binary Linker Metadata (`FLRMET02`)

Whenever proc-macros expand `#[mod_init]`, `#[client_init]`, `#[server_init]`, `#[pre_launch]`, `#[entrypoint]`, `#[mixin]`, `#[subclass]`, `#[access_widener]`, `bind_class!`, or `create_dynamic_proxy`, they emit serialized `ModMetadataRecord` bytes prefixed with magic bytes `FLRMET02` into OS-native linker sections (`crates/fabric-rs-macros/src/section.rs`):

- **Linux / ELF**: `.flr_meta`
- **Windows / PE-COFF**: `.flrmeta`
- **macOS / Mach-O**: `__DATA,__flr_meta`

`crates/cargo-fabric/src/tree_shaker.rs` inspects the compiled binary via `object` (`read_core`, `elf`, `pe`, `macho`), with a fallback full-binary scan if linkers merged custom sections. Because metadata comes directly from the compiled binary, `cargo-fabric` knows the exact entrypoints, mixins, subclasses, access wideners, dynamic proxy usage, and `JavaClassRef` bindings your mod actually compiled!

---

## 2. Handler Tree-Shaking & Isolated Namespaces

Every mod receives an isolated Java package prefix (`clean_id` = lowercase `[a-z0-9_]` of `fabric.id`):

```text
dev/fabricrs/mod_<clean_id>/
├── FlrLoader.class            # Always emitted (relocated FlrRuntimeLoader or FlrThinLoader)
├── RustBootstrap.class        # Always emitted (implements ONLY declared Fabric entrypoints)
├── NativeBridge.class         # Emitted ONLY if dynamic JVM Proxy / events are used
├── MixinTrampolines.class     # Emitted ONLY if #[mixin] is used
├── mixins/Mixin*.class        # Emitted ONLY per #[mixin] module
├── SubclassTrampolines.class  # Emitted ONLY if #[subclass] is used
└── sub/*.class                # Emitted ONLY per #[subclass] module
```

Because both Java class names and JNI symbol names (`Java_dev_fabricrs_mod_1<clean_id>_...`) are scoped to `<clean_id>`, two or more FLR v2 mods loaded in the same JVM never collide on symbols or classloaders.

---

## 3. Pure-Rust JVM Classfile Writer (`jvm_writer.rs`)

`crates/fabric-rs-codegen/src/jvm_writer.rs` generates valid JVM `.class` files without external Java build tools (`asm` / `javac` at package time):
- Full Constant Pool builder (`Utf8`, `Class`, `NameAndType`, `Fieldref`, `Methodref`, `InterfaceMethodref`, `String`, `Integer`, `Float`, `Long`, `Double`) and RuntimeVisible/Invisible Java Annotations (`@Mixin`, `@Inject`, `@At`, `@Redirect`, `@ModifyArg`, etc.).
- Code attribute generator tracking max stack, max locals, basic blocks, control-flow labels, exception tables, and **exact `StackMapTable` frames** (`VerificationType::Object`, `Top`, `Integer`, `Long`, `UninitializedThis`, etc.) passing `java -Xverify:all`.
- Constant-pool class relocator (`class_reader.rs`) used to relocate precompiled Java 8 `FlrRuntimeLoader` / `FlrThinLoader` templates cleanly into `dev/fabricrs/mod_<clean_id>/FlrLoader`.

---

## 4. Dual-Mode Version Compatibility (`26.x+` vs `<= 1.21.11`)

FLR v2 adapts seamlessly at both build time and runtime:

| Aspect | Unobfuscated (`26.x+`) | Obfuscated (`<= 1.21.11`) |
| :--- | :--- | :--- |
| `SdkIndex.is_obfuscated` | `false` | `true` |
| Mappings | None needed (`Ok(None)`) | Mojang `client_mappings` merged with Fabric `intermediary-v2.jar` (`MappingMerger`) |
| `fabric_rs_mappings.bin` | Omitted (`0` bytes) | Included (`FLRMAP02` zlib), **tree-shaken** strictly to classes found in binary ASCII strings + `FLRMET02` + `CORE_RUNTIME_CLASSES` |
| Mixin refmap | Not needed (`refmap` omitted) | `<clean_id>.refmap.json` generated with Intermediary `Lclass;method(desc)ret` mappings |
| Access Widener namespace | `"official"` | Remapped to `"intermediary"` |
| Runtime `JvmContext` & wrappers | Probes `SharedConstants` / `Identifier` directly | Probed at startup in `mappings.rs` (`Lnet/minecraft/class_2960;`), dynamically remaps class names, descriptors, fields & methods with fallback chains (e.g. `Identifier` vs `ResourceLocation`, `CompoundTag::getIntOr` vs `getInt`) |

---

## 5. Threading, Memory Safety & Panic Boundaries

- **JNI Frame Safety**: `JvmContext::with_local_frame` pushes JNI local frames for loops/high-frequency calls; `GlobalObject<T>` wraps `GlobalRef` with `Send + Sync` so persistent Minecraft objects outlive callbacks safely.
- **No Unwinding Across FFI**: `panic_guard::catch_and_throw_unit` and `catch_and_throw_obj` run every entrypoint, event proxy, Mixin trampoline, and Subclass override inside `std::panic::catch_unwind`, converting `FabricError` or panics into clean Java `RuntimeException`s with descriptive `[fabric-rs] ...` messages.
- **Lookup Caching**: `jni_cache.rs` caches resolved `JClass` (`GlobalRef`), `jmethodID`, and `jfieldID` instances in `OnceLock` statics after dynamic mapping resolution.
