# Mixins, Java Subclasses, Access Wideners & `bind_class!`

FLR v2 lets you extend Java classes, inject into Minecraft/Fabric bytecode with SpongePowered Mixin, widen private members, and bind arbitrary Java classes — **all in pure Rust**.

---

## 1. Java Subclassing in Rust (`#[subclass]`)

Minecraft APIs frequently require concrete subclasses of `Block`, `BlockEntity`, `Item`, `BlockEntityRenderer`, or `AbstractContainerMenu`. Declare them inside a Rust module annotated with `#[subclass]`:

```rust
use fabric_rs::jni::objects::{JObject, JValue};
use fabric_rs::prelude::*;

#[subclass(
    extends = "net.minecraft.world.level.block.Block",
    name = "ReactorBlock",
    constructors = [
        "(Lnet/minecraft/world/level/block/state/BlockBehaviour$Properties;)V"
    ],
    interfaces = [],
    super_methods = [
        "createBlockStateDefinition:(Lnet/minecraft/world/level/block/state/StateDefinition$Builder;)V"
    ],
    has_handle = false
)]
pub mod reactor_block {
    use super::*;

    #[override_method(
        name = "useWithoutItem",
        desc = "(Lnet/minecraft/world/level/block/state/BlockState;Lnet/minecraft/world/level/Level;Lnet/minecraft/core/BlockPos;Lnet/minecraft/world/entity/player/Player;Lnet/minecraft/world/phys/BlockHitResult;)Lnet/minecraft/world/InteractionResult;"
    )]
    pub fn on_use<'local>(
        ctx: &mut JvmContext<'local>,
        _this_obj: JObject<'local>,
        _state: &BlockState<'local>,
        level: &Level<'local>,
        _pos: &BlockPos<'local>,
        _player: &Player<'local>,
        _hit: &BlockHitResult<'local>,
    ) -> Result<InteractionResult, FabricError> {
        let _is_client = level.is_client_side(ctx)?;
        Ok(InteractionResult::Success)
    }
}
```

### Supported `#[subclass]` Attributes

| Attribute | Meaning |
| :--- | :--- |
| `extends = "..."` *(required)* | Java superclass (`a.b.C` or `a/b/C`) |
| `name = "..."` | Simple class name (defaults to PascalCase module name → emitted under `dev/fabricrs/mod_<clean_id>/sub/<Name>`) or full internal path |
| `constructors = [...]` | Superclass constructor JVM descriptors; omit to default to `()V` |
| `interfaces = [...]` | Additional Java interfaces to implement |
| `super_methods = [...]` | Generates `super_<alias>(ctx, &this_obj, args)` Rust helpers via bytecode `invokespecial` bridges (`"name:(desc)ret"` or `"alias=name:(desc)ret"`) |
| `has_handle = true \| false` | When `true` (default), adds `public long flrHandle` plus constructors accepting trailing `J` handle, and generates `new_with_handle`, `get_handle`, `borrow_state`, `clone_state`, `borrow_obj`, `take_handle` helpers inside the module |
| `signature = "..."` | Optional JVM generic `Signature` attribute for generic superclasses/interfaces |
| `validate = true \| false` | Controls compile-time `.flridx` verification (activated automatically during `cargo fabric build` or when `.flridx` matches `mc_version`) |

### `#[override_method]` & Typed Hook Parameters (`0.3.0`)

- `name = "..."` — Java method name to override (in `named` Mojmap form; automatically remapped against `SdkIndex` for Intermediary builds).
- `desc = "..."` — JVM method descriptor.
- `static_method = true` — Emits static method override (`ACC_STATIC`).
- `super_call = true` (or `call_super = true`) — Generates `super_<fn_ident>(ctx, &this_obj, args)` calling `super.<name>(...)`.
- `optional = true` / `validate = false` — Disables `.flridx` missing-method compile errors for cross-version overrides (e.g. `use` on `<= 1.20.4` alongside `useWithoutItem` on `1.20.5+`).
- `signature = "..."` — Optional generic JVM method `Signature`.
- Both `#[override_method]` and `#[mixin]` hooks accept **either** legacy raw `args: &[JObject<'local>]` **or typed arguments** (`bool`, `i8`, `i16`, `u16`, `i32`, `i64`, `f32`, `f64`, `String`, `&BlockState<'local>`, `&Level<'local>`, etc.) checked against the JVM descriptor at compile time; standalone marker attributes placed outside `#[mixin]`/`#[subclass]` fail fast with `compile_error!`.

Every `#[subclass]` module exposes `pub const JAVA_CLASS: &'static str` alongside constructor/handle helpers (`new_instance`, `new_with_handle`, `borrow_obj`, `take_handle`, etc.).

---

## 2. Mixins (`#[mixin]`)

Annotate a Rust module with `#[mixin]` and mark hook functions with Mixin injector attributes. `cargo-fabric` synthesizes the real Mixin `.class`, `MixinTrampolines.class`, `<clean_id>.mixins.json`, and `<clean_id>.refmap.json` (on obfuscated MC):

```rust
#[mixin(
    target = "net.minecraft.world.entity.LivingEntity",
    priority = 1000,
    side = "common", // "common" | "client" | "server"
    remap = true
)]
pub mod living_entity_mixin {
    use fabric_rs::jni::objects::JObject;
    use fabric_rs::prelude::*;

    #[inject(method = "jumpFromGround()V", at = "HEAD", cancellable = true)]
    pub fn on_jump<'local>(
        _ctx: &mut JvmContext<'local>,
        _this: JObject<'local>,
        _ci: CallbackInfo<'local>,
    ) {
        // Call `_ci.cancel(...)` when canceling execution
    }
}
```

### Supported Method Attributes inside `#[mixin]`

| Attribute | Key Parameters | Rust Signature |
| :--- | :--- | :--- |
| `#[inject(...)]` | `method`, `desc`, `at` (`"HEAD"`, `"RETURN"`, `"TAIL"`, `"INVOKE"`, etc.), `at_value` / `target`, `cancellable`, `ordinal` | `fn(ctx, this, ci: CallbackInfo)` or `(ctx, this, ci, args: &[JObject])` returning `()` or `Result<(), FabricError>` |
| `#[redirect(...)]` | `method`, `desc`, `at`, `at_value` / `target`, `ordinal` | `fn(ctx, this, args: &[JObject]) -> [Result<]JObject[>]` |
| `#[wrap_operation(...)]` | `method`, `desc`, `at`, `at_value` / `target`, `ordinal` | `fn(ctx, this, args: &[JObject]) -> [Result<]JObject[>]` |
| `#[modify_arg(...)]` | `method`, `desc`, `at`, `at_value`, `index`, `ordinal` | `fn(ctx, this, val: JObject) -> [Result<]JObject[>]` |
| `#[modify_variable(...)]` | `method`, `desc`, `at`, `at_value`, `ordinal` | `fn(ctx, this, val: JObject) -> [Result<]JObject[>]` |
| `#[modify_return_value(...)]` | `method`, `desc`, `at`, `ordinal` | `fn(ctx, this, val: JObject) -> [Result<]JObject[>]` |
| `#[accessor(...)]` | `field`, `desc` | Field accessor bridge |
| `#[invoker(...)]` | `method`, `desc` | Method invoker bridge |

---

## 3. Access Wideners (`#[access_widener]`)

Widen Java classes, methods, or fields declaratively in Rust:

```rust
#[access_widener(extendable, class = "net.minecraft.world.entity.LivingEntity")]
#[access_widener(accessible, class = "net.minecraft.world.entity.LivingEntity", method = "jumpFromGround", desc = "()V")]
const _: () = ();
```

Supported access kinds: `accessible`, `extendable`, `mutable`.  
Targets:
- `class = "<owner>"`
- `class = "<owner>", method = "<name>", desc = "<jvm_desc>"`
- `class = "<owner>", field = "<name>", desc = "<jvm_type>"`

You can also point `[package.metadata.fabric].access_widener` at an external `.accesswidener` file; both sources are merged and automatically remapped (`intermediary` for `<= 1.21.11`, `official` for `26.x+`).

---

## 4. Compile-Time Bindings (`bind_class!` & `cargo fabric bindings`)

When you need a Minecraft, Fabric API, or third-party mod class not yet wrapped in `fabric_rs::api`:

```rust
bind_class!("net.minecraft.SharedConstants" as McSharedConstants);
// Unquoted Java paths also work:
// bind_class!(net.minecraft.SharedConstants);
```

At compile time, `fabric-rs-macros` reads `.flr/sdk.flridx` (or `FLR_SDK_INDEX` / `~/.cache/flr/index/mc_<ver>.flridx`) and emits:
- Typed Rust wrapper struct implementing `McObject<'local>`
- Constructors, static/instance methods, fields, and `FLRMET02` `JavaClassRef` tracking (so unused classes in Intermediary mappings still get tree-shaken cleanly!)

To inspect the exact generated Rust code before committing:

```bash
cargo fabric bindings --class net.minecraft.SharedConstants
```
